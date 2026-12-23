//! Turns a recording into one animated SVG.
//!
//! Each terminal row is a strip holding every state the row ever had, laid out
//! side by side. A stepped CSS animation moves the right state into view, so
//! only rows that change cost anything, and only when they change.

use crate::boxdraw::{self, num};
use crate::config::{Config, Grid};
use crate::font::{self, Fonts};
use crate::record::Recording;
use crate::screen::{Frame, Ink, Row, RowId, Rows};
use crate::theme::Theme;
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;

/// How long the cursor stays on, then off, like xterm.js.
const BLINK_MS: f64 = 600.0;
/// States per line of a strip. Browsers dislike extremely wide pictures.
const PER_LINE: usize = 16;

/// What has to be styled, collected while drawing rows.
#[derive(Default)]
struct Used {
    inks: BTreeSet<&'static str>,
    ansi: BTreeSet<u8>,
    regular: BTreeSet<char>,
    bold: BTreeSet<char>,
    styles: BTreeSet<&'static str>,
}

struct Painter<'a> {
    cfg: &'a Config,
    grid: Grid,
    fonts: &'a Fonts,
    used: Used,
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            // Not allowed in XML, escaped or not.
            '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// Colors 16 to 255, which themes do not touch.
fn xterm(i: u8) -> (u8, u8, u8) {
    if i >= 232 {
        let v = 8 + 10 * (i - 232);
        return (v, v, v);
    }
    let i = i - 16;
    let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
    (level(i / 36), level(i / 6 % 6), level(i % 6))
}

/// Attributes that set the fill, as a class where a theme decides.
enum Fill {
    None,
    Class(String),
    Attr(String),
}

impl Painter<'_> {
    fn fill(&mut self, ink: Ink, default: &'static str) -> Fill {
        let mut named = |n: &'static str| {
            self.used.inks.insert(n);
            Fill::Class(n.to_string())
        };
        match ink {
            Ink::Default if default == "fg" => Fill::None,
            Ink::Default => named(default),
            Ink::Foreground => named("fg"),
            Ink::Background => named("bg"),
            Ink::Cursor => named("cu"),
            Ink::Indexed(i @ 0..16) => {
                self.used.ansi.insert(i);
                Fill::Class(format!("a{i}"))
            }
            Ink::Indexed(i) => {
                let (r, g, b) = xterm(i);
                Fill::Attr(format!("#{r:02x}{g:02x}{b:02x}"))
            }
            Ink::Rgb(r, g, b) => Fill::Attr(format!("#{r:02x}{g:02x}{b:02x}")),
        }
    }

    fn attrs(fill: Fill, extra: &[&str]) -> String {
        let mut classes: Vec<String> = extra.iter().map(|s| s.to_string()).collect();
        let mut out = String::new();
        match fill {
            Fill::Class(c) => classes.insert(0, c),
            Fill::Attr(a) => out = format!(" fill=\"{a}\""),
            Fill::None => {}
        }
        if !classes.is_empty() {
            out += &format!(" class=\"{}\"", classes.join(" "));
        }
        out
    }

    /// Draws one row with its top left corner at the origin.
    fn row(&mut self, row: &Row) -> String {
        let (w, h) = (self.grid.cell_w, self.grid.cell_h);
        let mut out = String::new();
        let mut cols = Vec::with_capacity(row.len());
        let mut x = 0usize;
        for c in row {
            cols.push(x);
            x += c.width as usize;
        }

        // Backgrounds, with everything of one color in one path.
        let mut grounds: Vec<(Ink, String)> = Vec::new();
        let mut i = 0;
        while i < row.len() {
            let bg = row[i].style.bg;
            let from = i;
            while i < row.len() && row[i].style.bg == bg {
                i += 1;
            }
            if bg == Ink::Default {
                continue;
            }
            let end = cols[i - 1] + row[i - 1].width as usize;
            let rect = boxdraw::rect(cols[from] as f64 * w, 0.0, (end - cols[from]) as f64 * w, h);
            match grounds.iter_mut().find(|g| g.0 == bg) {
                Some((_, path)) => *path += &rect,
                None => grounds.push((bg, rect)),
            }
        }
        for (bg, path) in grounds {
            let fill = self.fill(bg, "bg");
            self.used.styles.insert("k");
            let _ = write!(out, "<path d=\"{path}\"{}/>", Self::attrs(fill, &["k"]));
        }

        // Lines and blocks. Those that look alike share one path, so there are
        // no seams between them.
        let mut shapes: Vec<(String, String)> = Vec::new();
        let mut i = 0;
        while i < row.len() {
            let c = row[i];
            if !boxdraw::is_drawn(c.ch) {
                i += 1;
                continue;
            }
            let from = i;
            i += 1;
            while i < row.len() && boxdraw::stretches(c.ch) && row[i] == c {
                i += 1;
            }
            // Where two transparent lines overlap, they would show a dot.
            let over = if c.style.faint { 0.0 } else { boxdraw::OVERLAP };
            let shape = boxdraw::shape(c.ch, cols[from] as f64 * w, w, h, i - from, over).expect("is_drawn");
            let fill = self.fill(c.style.fg, "fg");
            let mut extra = Vec::new();
            if shape.solid {
                self.used.styles.insert("k");
                extra.push("k");
            }
            let mut opacity = shape.opacity.unwrap_or(1.0);
            if c.style.faint {
                opacity *= 0.5;
            }
            let mut attrs = Self::attrs(fill, &extra);
            if opacity < 1.0 {
                let _ = write!(attrs, " opacity=\"{}\"", num(opacity));
            }
            match shapes.iter_mut().find(|s| s.0 == attrs) {
                Some((_, path)) => *path += &shape.path,
                None => shapes.push((attrs, shape.path)),
            }
        }
        for (attrs, path) in shapes {
            let _ = write!(out, "<path d=\"{path}\"{attrs}/>");
        }

        // Text, in runs of equal style. Characters outside the bundled font are
        // placed one by one, because nobody knows how wide they will be.
        struct Run {
            x: f64,
            text: String,
            attrs: String,
        }
        let mut runs: Vec<Run> = Vec::new();
        let mut open: Option<crate::screen::Style> = None;
        let mut gap = 0usize;
        for (i, c) in row.iter().enumerate() {
            let s = c.style;
            let plain_space = c.ch == ' ' && !s.underline && !s.strike;
            if plain_space {
                gap += 1;
                continue;
            }
            if boxdraw::is_drawn(c.ch) {
                open = None;
                gap = 0;
                continue;
            }
            let key = crate::screen::Style { bg: Ink::Default, ..s };
            let flows = c.width == 1 && self.fonts.is_bundled(c.ch);
            if s.bold { &mut self.used.bold } else { &mut self.used.regular }.insert(c.ch);
            if flows && open == Some(key) && gap <= 12 {
                let run = runs.last_mut().unwrap();
                run.text.extend(std::iter::repeat_n(' ', gap));
                run.text.push(c.ch);
            } else {
                let mut extra: Vec<&'static str> = Vec::new();
                if s.bold {
                    extra.push("b");
                }
                if s.faint {
                    extra.push("d");
                }
                if s.italic {
                    extra.push("i");
                }
                match (s.underline, s.strike) {
                    (true, true) => extra.push("us"),
                    (true, _) => extra.push("u"),
                    (_, true) => extra.push("s"),
                    _ => {}
                }
                if !flows {
                    extra.push("w");
                }
                self.used.styles.extend(extra.iter());
                let fill = self.fill(s.fg, "fg");
                let left = cols[i] as f64 * w;
                runs.push(Run {
                    x: if flows { left } else { left + c.width as f64 * w / 2.0 },
                    text: c.ch.to_string(),
                    attrs: Self::attrs(fill, &extra),
                });
                open = flows.then_some(key);
            }
            gap = 0;
        }
        let y = num((h - font::HEIGHT * self.cfg.font_size) / 2.0 + font::ASCENT * self.cfg.font_size);
        match runs.as_slice() {
            [] => {}
            [r] => {
                let x = if r.x == 0.0 { String::new() } else { format!(" x=\"{}\"", num(r.x)) };
                let _ = write!(out, "<text{x} y=\"{y}\"{}>{}</text>", r.attrs, escape(&r.text));
            }
            _ => {
                let _ = write!(out, "<text y=\"{y}\">");
                for r in &runs {
                    if r.x == 0.0 && r.attrs.is_empty() {
                        out += &escape(&r.text);
                    } else {
                        let _ =
                            write!(out, "<tspan x=\"{}\"{}>{}</tspan>", num(r.x), r.attrs, escape(&r.text));
                    }
                }
                out += "</text>";
            }
        }
        out
    }

    fn colors(&self, t: &Theme) -> String {
        let mut css = format!(".t{{fill:{}}}", t.foreground);
        for n in &self.used.inks {
            let c = match *n {
                "fg" => &t.foreground,
                "bg" => &t.background,
                _ => &t.cursor,
            };
            let _ = write!(css, ".{n}{{fill:{c}}}");
        }
        for i in &self.used.ansi {
            let _ = write!(css, ".a{i}{{fill:{}}}", t.ansi[*i as usize]);
        }
        css
    }
}

/// Percentages precise enough to tell two neighboring ticks apart.
struct Clock {
    end: f64,
    digits: usize,
}

impl Clock {
    fn new(end: u64) -> Clock {
        Clock { end: end as f64, digits: (end as f64).log10().ceil().max(1.0) as usize }
    }
    fn at(&self, tick: f64) -> String {
        let s = format!("{:.*}", self.digits, tick / self.end * 100.0);
        let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
        format!("{s}%")
    }
}

fn translate(x: f64, y: f64) -> String {
    match (num(x).as_str(), num(y).as_str()) {
        ("0", "0") => "none".into(),
        (x, "0") => format!("translate({x}px)"),
        (x, y) => format!("translate({x}px,{y}px)"),
    }
}

/// The states of one terminal row over time.
///
/// Typing makes a row grow by a character at a time. Rather than storing every
/// step, the finished text is stored once and a curtain in the background color
/// hides the part that has not been typed yet.
#[derive(Debug, PartialEq)]
struct Strip {
    /// The contents, side by side.
    slots: Vec<RowId>,
    /// Which slot is in view from when on.
    moves: Vec<(u64, usize)>,
    /// The column where the curtain starts. Empty if the row needs no curtain.
    cuts: Vec<(u64, usize)>,
}

impl Strip {
    fn new(changes: &[(u64, RowId)], rows: &Rows) -> Strip {
        let columns = |row: &Row| row.iter().map(|c| c.width as usize).sum::<usize>();
        let mut slots: Vec<RowId> = Vec::new();
        let mut steps: Vec<(u64, usize, usize)> = Vec::new();
        for (at, id) in changes {
            let row = rows.get(*id);
            // Look at the newest states first: that is where typing continues.
            let found = slots.iter().rposition(|s| s == id).or_else(|| {
                let near = slots.len().saturating_sub(8);
                let fits = |s: &RowId| {
                    let other = rows.get(*s);
                    other.starts_with(row) || row.starts_with(other)
                };
                slots[near..].iter().rposition(fits).map(|i| near + i)
            });
            let slot = found.unwrap_or(slots.len());
            match slots.get_mut(slot) {
                None => slots.push(*id),
                Some(s) if rows.get(*s).len() < row.len() => *s = *id,
                Some(_) => {}
            }
            steps.push((*at, slot, columns(row)));
        }
        let mut moves: Vec<(u64, usize)> = Vec::new();
        let mut cuts: Vec<(u64, usize)> = Vec::new();
        let mut partial = false;
        for (at, slot, cut) in steps {
            if moves.last().is_none_or(|m| m.1 != slot) {
                moves.push((at, slot));
            }
            let whole = columns(rows.get(slots[slot]));
            partial |= cut < whole;
            // A finished row only needs the curtain out of the way.
            let clear = cut == whole && cuts.last().is_some_and(|c| c.1 >= whole);
            if !clear && cuts.last().is_none_or(|c| c.1 != cut) {
                cuts.push((at, cut));
            }
        }
        if !partial {
            cuts.clear();
        }
        Strip { slots, moves, cuts }
    }
}

/// The frames to draw and how long they last.
pub struct Film<'a> {
    pub frames: &'a [Frame],
    pub rows: &'a Rows,
    pub end: u64,
    pub fps: u32,
    pub label: &'a str,
    /// Stored in the file for `svhs check`.
    pub transcript: Option<String>,
}

impl<'a> Film<'a> {
    pub fn new(rec: &'a Recording, label: &'a str, transcript: Option<String>) -> Film<'a> {
        Film { frames: &rec.frames, rows: &rec.rows, end: rec.end, fps: rec.fps, label, transcript }
    }
}

pub fn render(film: &Film, cfg: &Config, grid: Grid, fonts: &Fonts) -> Result<String> {
    let mut p = Painter { cfg, grid, fonts, used: Used::default() };
    let first = film.frames[0].at;
    let clock = Clock::new((film.end - first).max(1));
    let seconds = (film.end - first).max(1) as f64 / film.fps as f64 / cfg.playback_speed;
    let (tw, th) = (grid.cols as f64 * grid.cell_w, grid.rows as f64 * grid.cell_h);
    // States sit far enough apart that nothing leaks in from a neighbor.
    let (step_x, step_y) = (tw + 4.0 * grid.cell_w, th + 4.0 * grid.cell_h);

    // When each row changes, and to what.
    let mut changes: Vec<Vec<(u64, RowId)>> = vec![Vec::new(); grid.rows];
    for f in film.frames {
        for (y, id) in f.rows.iter().enumerate().take(grid.rows) {
            if changes[y].last().is_none_or(|(_, last)| last != id) {
                changes[y].push((f.at - first, *id));
            }
        }
    }
    let strips: Vec<Strip> = changes.iter().map(|c| Strip::new(c, film.rows)).collect();
    let mut homes: HashMap<RowId, usize> = HashMap::new();
    for id in strips.iter().flat_map(|s| &s.slots) {
        *homes.entry(*id).or_default() += 1;
    }

    // Rows that show up in several places, as when output scrolls.
    let mut defs = String::new();
    let mut shared: BTreeMap<RowId, usize> = BTreeMap::new();
    let mut body = String::new();
    let mut frames_css = String::new();
    let place = |slot: usize| ((slot % PER_LINE) as f64 * step_x, (slot / PER_LINE) as f64 * step_y);
    for (y, strip) in strips.iter().enumerate() {
        let mut drawn = String::new();
        for (slot, id) in strip.slots.iter().enumerate() {
            let content = film.rows.get(*id);
            if content.is_empty() {
                continue;
            }
            let (sx, sy) = place(slot);
            if homes[id] > 1 {
                let next = shared.len();
                let n = *shared.entry(*id).or_insert_with(|| {
                    let _ = write!(defs, "<g id=\"l{next}\">{}</g>", p.row(content));
                    next
                });
                let at = |k: &str, v: f64| match num(v).as_str() {
                    "0" => String::new(),
                    v => format!(" {k}=\"{v}\""),
                };
                let _ = write!(drawn, "<use href=\"#l{n}\"{}{}/>", at("x", sx), at("y", sy));
            } else if slot == 0 {
                drawn += &p.row(content);
            } else {
                let row = p.row(content);
                let _ = write!(drawn, "<g transform=\"translate({},{})\">{row}</g>", num(sx), num(sy));
            }
        }
        if drawn.is_empty() {
            continue;
        }
        body += &match y {
            0 => "<g>".to_string(),
            _ => format!("<g transform=\"translate(0,{})\">", num(y as f64 * grid.cell_h)),
        };
        // An animated element, and where it rests when animation is off.
        let mut animate = |name: String, open: &str, keys: &[(u64, String)]| {
            let _ = write!(frames_css, "@keyframes {name}{{");
            for (at, to) in keys {
                let _ = write!(frames_css, "{}{{transform:{to}}}", clock.at(*at as f64));
            }
            frames_css.push('}');
            let rest = &keys.last().unwrap().1;
            format!("{open} style=\"animation-name:{name};transform:{rest}\"")
        };
        if strip.moves.len() > 1 {
            let keys: Vec<_> = strip
                .moves
                .iter()
                .map(|(at, slot)| (*at, translate(-place(*slot).0, -place(*slot).1)))
                .collect();
            let open = animate(format!("r{y}"), "<g class=\"r\"", &keys);
            let _ = write!(body, "{open}>{drawn}</g>");
        } else {
            body += &drawn;
        }
        if !strip.cuts.is_empty() {
            let keys: Vec<_> =
                strip.cuts.iter().map(|(at, col)| (*at, translate(*col as f64 * grid.cell_w, 0.0))).collect();
            let open = animate(format!("t{y}"), "<path class=\"bg k r\"", &keys);
            p.used.styles.insert("k");
            let _ = write!(body, "{open} d=\"{}\"/>", boxdraw::rect(0.0, 0.0, tw, grid.cell_h));
        }
        body += "</g>";
    }

    // The cursor blinks once nothing has happened for a while.
    let tick_ms = 1000.0 / film.fps as f64;
    let blink = BLINK_MS / tick_ms;
    let mut cursor: Vec<(f64, Option<(usize, usize)>)> = Vec::new();
    for (i, f) in film.frames.iter().enumerate() {
        let (from, to) =
            ((f.at - first) as f64, (film.frames.get(i + 1).map_or(film.end, |n| n.at) - first) as f64);
        let mut push = |at: f64, c| {
            if cursor.last().is_none_or(|(_, last)| *last != c) {
                cursor.push((at, c));
            }
        };
        push(from, f.cursor);
        if cfg.cursor_blink && f.cursor.is_some() && film.frames.len() > 1 {
            let mut n = 1;
            while from + blink * (n as f64) < to {
                push(from + blink * n as f64, if n % 2 == 1 { None } else { f.cursor });
                n += 1;
            }
        }
    }
    let mut cursor_svg = String::new();
    if cursor.iter().any(|c| c.1.is_some()) {
        p.used.inks.insert("cu");
        let at = |c: (usize, usize)| translate(c.0 as f64 * grid.cell_w, c.1 as f64 * grid.cell_h);
        let shape = format!("<path d=\"{}\" class=\"cu", boxdraw::rect(0.0, 0.0, grid.cell_w, grid.cell_h));
        let last = film.frames.last().unwrap().cursor;
        let rest = match last {
            Some(c) => format!("transform:{}", at(c)),
            None => "visibility:hidden".into(),
        };
        if cursor.len() == 1 {
            cursor_svg = format!("{shape}\" style=\"{rest}\"/>");
        } else {
            frames_css += "@keyframes c{";
            let (mut shown, mut spot) = (None, None);
            for (t, c) in &cursor {
                let mut state = Vec::new();
                if shown != Some(c.is_some()) {
                    shown = Some(c.is_some());
                    state.push(format!("visibility:{}", if c.is_some() { "visible" } else { "hidden" }));
                }
                if c.is_some() && spot != *c {
                    spot = *c;
                    state.push(format!("transform:{}", at(c.unwrap())));
                }
                let _ = write!(frames_css, "{}{{{}}}", clock.at(*t), state.join(";"));
            }
            frames_css.push('}');
            cursor_svg = format!("{shape} r\" style=\"animation-name:c;{rest}\"/>");
        }
    }

    // The window around it.
    p.used.inks.insert("bg");
    let (wx, wy, ww, wh) = cfg.window(&grid);
    let mut frame = String::new();
    if let Some(fill) = cfg.margin_fill.as_deref().filter(|f| *f != "none") {
        let _ = write!(
            frame,
            "<path d=\"{}\" fill=\"{fill}\"/>",
            boxdraw::rect(0.0, 0.0, grid.width, grid.height)
        );
    }
    let _ = write!(
        frame,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{} class=\"bg\"/>",
        num(wx),
        num(wy),
        num(ww),
        num(wh),
        if cfg.border_radius > 0.0 { format!(" rx=\"{}\"", num(cfg.border_radius)) } else { String::new() },
    );
    if let Some(style) = &cfg.window_bar {
        let size = cfg.window_bar_size;
        let ring = style.starts_with("Rings");
        let r = if ring { size / 5.0 } else { size / 6.0 };
        let step = 2.0 * r + size / 6.0;
        for (i, color) in ["#ff4f4d", "#febb00", "#00cc1d"].iter().enumerate() {
            let off = size / 2.0 + i as f64 * step;
            let cx = if style.ends_with("Right") { wx + ww - off } else { wx + off };
            let paint = if ring {
                format!("fill=\"none\" stroke=\"#999\" stroke-width=\"{}\"", num((r / 5.0).max(1.0)))
            } else {
                format!("fill=\"{color}\"")
            };
            let _ = write!(
                frame,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" {paint}/>",
                num(cx),
                num(wy + size / 2.0),
                num(r)
            );
        }
    }

    let (faces, names) = p.fonts.css(&p.used.regular, &p.used.bold)?;
    let mut css = faces;
    let _ = write!(
        css,
        "text{{font:{}px {names},ui-monospace,SFMono-Regular,Menlo,Consolas,monospace",
        num(cfg.font_size)
    );
    let spacing = grid.cell_w - font::ADVANCE * cfg.font_size;
    if spacing.abs() > 0.001 {
        let _ = write!(css, ";letter-spacing:{}px", num(spacing));
    }
    css += ";white-space:pre}";
    css += &p.colors(&cfg.theme);
    for s in &p.used.styles {
        css += match *s {
            "b" => ".b{font-weight:700}",
            "d" => ".d{fill-opacity:.5}",
            "i" => ".i{font-style:italic}",
            "u" => ".u{text-decoration:underline}",
            "s" => ".s{text-decoration:line-through}",
            "us" => ".us{text-decoration:underline line-through}",
            "w" => ".w{text-anchor:middle;letter-spacing:0}",
            _ => ".k{shape-rendering:crispEdges}",
        };
    }
    if let Some(light) = &cfg.light_theme {
        let _ = write!(css, "@media(prefers-color-scheme:light){{{}}}", p.colors(light));
    }
    if !frames_css.is_empty() {
        let offset = cfg.loop_offset.rem_euclid(100.0) / 100.0 * seconds;
        let delay = if offset > 0.0 { format!(";animation-delay:-{offset:.3}s") } else { String::new() };
        let _ = write!(
            css,
            ".r{{animation:{seconds:.3}s step-end infinite{delay}}}{frames_css}\
             @media(prefers-reduced-motion:reduce){{.r{{animation:none}}}}"
        );
    }

    let (width, height) = (num(grid.width), num(grid.height));
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
         viewBox=\"0 0 {width} {height}\" role=\"img\" aria-label=\"{}\" xml:space=\"preserve\">",
        escape(film.label)
    );
    if let Some(t) = &film.transcript {
        let _ = write!(out, "<metadata id=\"svhs\">{}</metadata>", escape(t));
    }
    let _ = write!(out, "<style>{css}</style>");
    if !defs.is_empty() {
        let _ = write!(out, "<defs>{defs}</defs>");
    }
    let _ = write!(
        out,
        "{frame}<svg x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" class=\"t\">{body}{cursor_svg}</svg></svg>",
        num(grid.x),
        num(grid.y),
        num(tw),
        num(th)
    );
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use avt::Terminal;

    /// Renders terminal output given as (tick, text) pairs.
    fn film(steps: &[(u64, &str)], end: u64, setup: impl Fn(&mut Config)) -> String {
        let mut cfg = Config { columns: Some(20), rows: Some(3), ..Config::default() };
        setup(&mut cfg);
        let grid = cfg.grid();
        let mut term = Terminal::with_scrollback(20, 3, None).unwrap();
        let mut rows = Rows::default();
        let frames: Vec<Frame> = steps
            .iter()
            .map(|(at, s)| {
                term.feed(*s);
                crate::screen::capture(&term, &mut rows, *at, 0)
            })
            .collect();
        let film = Film { frames: &frames, rows: &rows, end, fps: 50, label: "test", transcript: None };
        render(&film, &cfg, grid, &Fonts::load(&[]).unwrap()).unwrap()
    }

    #[test]
    fn untouched_rows_are_not_animated() {
        let s = film(&[(0, "still\r\n"), (10, "a"), (20, "\rb")], 50, |_| {});
        assert!(s.contains("still"));
        assert!(!s.contains("@keyframes r0"));
        assert!(s.contains("@keyframes r1{0%{transform:none}40%{transform:translate(-336px)}}"), "{s}");
    }

    #[test]
    fn scrolled_rows_are_shared() {
        let s = film(&[(0, "one\r\ntwo\r\nthree"), (10, "\r\nfour")], 50, |_| {});
        assert_eq!(s.matches(">two<").count(), 1);
        assert_eq!(s.matches("href=\"#l").count(), 4);
    }

    #[test]
    fn text_is_escaped() {
        let s = film(&[(0, "<b>&\"</b>")], 50, |_| {});
        assert!(s.contains("&lt;b&gt;&amp;&quot;&lt;/b&gt;"));
    }

    #[test]
    fn the_cursor_blinks_only_when_idle() {
        let on = film(&[(0, "a")], 200, |_| {});
        assert!(!on.contains("@keyframes"), "a still picture has no animation");
        let s = film(&[(0, "a"), (10, "b")], 200, |_| {});
        assert!(s.contains("20%{visibility:hidden}"), "{s}");
        let s = film(&[(0, "a"), (10, "b")], 200, |c| c.cursor_blink = false);
        assert!(!s.contains("%{visibility:hidden}"));
    }

    #[test]
    fn a_light_theme_becomes_a_media_query() {
        let s = film(&[(0, "\x1b[31mred")], 50, |c| {
            c.light_theme = Some(crate::theme::find("Catppuccin Latte").unwrap())
        });
        assert!(s.contains("@media(prefers-color-scheme:light){.t{fill:"));
        assert_eq!(s.matches(".a1{fill:").count(), 2);
    }

    #[test]
    fn unknown_glyphs_are_placed_one_by_one() {
        let s = film(&[(0, "a界b\x1b[?25l")], 50, |_| {});
        assert!(s.contains("<tspan x=\"28\" class=\"w\">界</tspan><tspan x=\"42\">b</tspan>"), "{s}");
    }

    #[test]
    fn typing_stores_the_finished_line_once() {
        let s = film(&[(0, "> "), (5, "l"), (10, "s"), (15, "\x08\x1b[K"), (20, "x")], 50, |_| {});
        assert_eq!(s.matches("&gt; ls").count(), 1);
        assert_eq!(s.matches("&gt; lx").count(), 1);
        assert_eq!(s.matches("<text").count(), 2);
        // The curtain follows the text, back and forth.
        let t = "@keyframes t0{0%{transform:translate(14px)}10%{transform:translate(42px)}\
                 20%{transform:translate(56px)}30%{transform:translate(42px)}40%{transform:translate(56px)}}";
        assert!(s.contains(t), "{s}");
    }

    #[test]
    fn colored_text_keeps_its_color_when_alone_in_a_row() {
        let s = film(&[(0, "\x1b[38;2;1;2;3m>")], 50, |_| {});
        assert!(s.contains("fill=\"#010203\">&gt;</text>"));
        assert!(!s.contains("text{fill"));
    }

    #[test]
    fn xterm_palette() {
        assert_eq!(xterm(16), (0, 0, 0));
        assert_eq!(xterm(196), (255, 0, 0));
        assert_eq!(xterm(231), (255, 255, 255));
        assert_eq!(xterm(232), (8, 8, 8));
        assert_eq!(xterm(255), (238, 238, 238));
    }
}
