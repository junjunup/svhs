//! Box drawing and block characters as vector shapes.
//!
//! Drawn from a font, these leave gaps between rows and drift in fallback
//! fonts. As shapes they always meet at the cell edges.

/// Arms of U+2500..=U+257F as left, right, up, down.
/// 0 none, 1 light, 2 heavy, 3 double. `----` is left to the font.
const ARMS: &str = "\
1100 2200 0011 0022 ---- ---- ---- ---- ---- ---- ---- ---- 0101 0201 0102 0202 \
1001 2001 1002 2002 0110 0210 0120 0220 1010 2010 1020 2020 0111 0211 0121 0112 \
0122 0221 0212 0222 1011 2011 1021 1012 1022 2021 2012 2022 1101 2101 1201 2201 \
1102 2102 1202 2202 1110 2110 1210 2210 1120 2120 1220 2220 1111 2111 1211 2211 \
1121 1112 1122 2121 1221 2112 1212 2221 2212 2122 1222 2222 ---- ---- ---- ---- \
3300 0033 0301 0103 0303 3001 1003 3003 0310 0130 0330 3010 1030 3030 0311 0133 \
0333 3011 1033 3033 3301 1103 3303 3310 1130 3330 3311 1133 3333 ---- ---- ---- \
---- ---- ---- ---- 1000 0010 0100 0001 2000 0020 0200 0002 1200 0012 2100 0021";

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// Path data relative to the start of the row.
    pub path: String,
    pub opacity: Option<f64>,
    /// Fills whole areas, so its edges should not be smoothed.
    pub solid: bool,
}

/// Rounds to what is visible and drops trailing zeros.
pub fn num(v: f64) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> String {
    format!("M{} {}h{}v{}h{}z", num(x), num(y), num(w), num(h), num(-w))
}

fn arms(c: char) -> Option<[u8; 4]> {
    let i = (c as u32).checked_sub(0x2500).filter(|i| *i < 0x80)? as usize;
    let b = &ARMS.as_bytes()[i * 5..i * 5 + 4];
    (b[0] != b'-').then(|| [b[0] - b'0', b[1] - b'0', b[2] - b'0', b[3] - b'0'])
}

/// Whether `n` copies in a row can be drawn as one shape `n` cells wide.
pub fn stretches(c: char) -> bool {
    matches!(c, '─' | '━' | '═' | '▀'..='█' | '░'..='▔')
}

pub fn is_drawn(c: char) -> bool {
    arms(c).is_some() || matches!(c, '╭'..='╰' | '\u{2580}'..='\u{259f}' | '\u{e0b0}' | '\u{e0b2}')
}

/// How far lines reach into the row below. Two smoothed edges that only touch
/// let the background shine through when the picture is scaled.
pub const OVERLAP: f64 = 0.6;

/// The shape of `c` in a cell of `w` by `h` at `x0`, with `n` cells merged into
/// one. Lines reach `over` beyond the bottom edge.
pub fn shape(c: char, x0: f64, w: f64, h: f64, n: usize, over: f64) -> Option<Shape> {
    let full = w * n as f64;
    let solid = |path: String| Some(Shape { path, opacity: None, solid: true });
    let line = |path: String| Some(Shape { path, opacity: None, solid: false });
    let t = (h / 22.0).round().max(1.0);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let rect = |x: f64, y: f64, w: f64, h: f64| rect(x0 + x, y, w, h);

    if let Some(all) = arms(c) {
        if n > 1 {
            let lines: &[(f64, f64)] = match all[0] {
                3 => &[(-t, t), (t, t)],
                2 => &[(0.0, 2.0 * t)],
                _ => &[(0.0, t)],
            };
            return line(lines.iter().map(|(o, k)| rect(0.0, cy + o - k / 2.0, full, *k)).collect());
        }
        return line(junction(all, x0, w, h, t, over));
    }

    let eighth = |k: u32| k as f64 / 8.0;
    let code = c as u32;
    match c {
        '╭'..='╰' => {
            let r = cx.min(cy);
            // Drawn for ╭, mirrored for the others.
            let (mx, my) = match c {
                '╭' => (false, false),
                '╮' => (true, false),
                '╯' => (true, true),
                _ => (false, true),
            };
            let x = |v: f64| num(x0 + if mx { w - v } else { v });
            let y = |v: f64| num(if my { h - v } else { v });
            let k = t / 2.0;
            let (cw, ccw) = if mx == my { (1, 0) } else { (0, 1) };
            let (big, small) = (num(r + k), num(r - k));
            line(format!(
                "M{} {}V{}A{big} {big} 0 0 {cw} {} {}H{}V{}H{}A{small} {small} 0 0 {ccw} {} {}V{}z",
                x(cx - k),
                y(h + over),
                y(cy + r),
                x(cx + r),
                y(cy - k),
                x(w),
                y(cy + k),
                x(cx + r),
                x(cx + k),
                y(cy + r),
                y(h + over),
            ))
        }
        '▀' => solid(rect(0.0, 0.0, full, h / 2.0)),
        '▁'..='█' => {
            let k = h * eighth(code - 0x2580);
            solid(rect(0.0, h - k, full, k))
        }
        '▉'..='▏' => solid(rect(0.0, 0.0, w * eighth(0x2590 - code), h)),
        '▐' => solid(rect(w / 2.0, 0.0, w / 2.0, h)),
        '░'..='▓' => Some(Shape {
            path: rect(0.0, 0.0, full, h),
            opacity: Some(0.25 * (code - 0x2590) as f64),
            solid: true,
        }),
        '▔' => solid(rect(0.0, 0.0, full, h / 8.0)),
        '▕' => solid(rect(w * 7.0 / 8.0, 0.0, w / 8.0, h)),
        '▖'..='▟' => {
            // Upper left, upper right, lower left, lower right.
            let q = [0b0010, 0b0001, 0b1000, 0b1011, 0b1001, 0b1110, 0b1101, 0b0100, 0b0110, 0b0111]
                [(code - 0x2596) as usize];
            let cells = [(8, 0.0, 0.0), (4, cx, 0.0), (2, 0.0, cy), (1, cx, cy)];
            solid(cells.iter().filter(|(b, ..)| q & b != 0).map(|(_, x, y)| rect(*x, *y, cx, cy)).collect())
        }
        '\u{e0b0}' => line(format!("M{0} 0L{1} {2}L{0} {3}z", num(x0), num(x0 + w), num(cy), num(h))),
        '\u{e0b2}' => line(format!("M{0} 0L{1} {2}L{0} {3}z", num(x0 + w), num(x0), num(cy), num(h))),
        _ => None,
    }
}

fn junction(all: [u8; 4], x0: f64, w: f64, h: f64, t: f64, over: f64) -> String {
    let [l, r, u, d] = all;
    let (cx, cy) = (w / 2.0, h / 2.0);
    let mut out = String::new();
    // One arm along its own axis. `from` and `to` are distances from the center,
    // positive towards the cell's edge.
    let mut arm = |dir: usize, offset: f64, from: f64, thick: f64| {
        let (a, k) = (offset - thick / 2.0, thick);
        out += &match dir {
            0 => rect(x0, cy + a, cx - from, k),
            1 => rect(x0 + cx + from, cy + a, w - cx - from, k),
            2 => rect(x0 + cx + a, 0.0, k, cy - from),
            _ => rect(x0 + cx + a, cy + from, k, h - cy - from + over),
        };
    };
    for dir in 0..4 {
        let weight = all[dir];
        if weight == 0 {
            continue;
        }
        let opposite = all[dir ^ 1];
        // The arms at the negative and positive side of this one.
        let (neg, pos) = if dir < 2 { (u, d) } else { (l, r) };
        if weight == 3 {
            for (offset, near, far) in [(-t, neg, pos), (t, pos, neg)] {
                let from = match (near, far) {
                    (3, _) => t - t / 2.0,
                    (_, 3) => -t - t / 2.0,
                    _ => 0.0,
                };
                arm(dir, offset, from, t);
            }
            continue;
        }
        let thick = weight as f64 * t;
        let widest = neg.max(pos);
        let from = match (neg, pos) {
            _ if opposite != 0 => 0.0,
            (3, 3) => t / 2.0,
            (3, _) | (_, 3) => -t * 1.5,
            _ => -(widest as f64) * t / 2.0,
        };
        arm(dir, 0.0, from, thick);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_covers_the_whole_block() {
        assert_eq!(ARMS.split(' ').count(), 128);
        assert_eq!(arms('┼'), Some([1, 1, 1, 1]));
        assert_eq!(arms('╋'), Some([2, 2, 2, 2]));
        assert_eq!(arms('╬'), Some([3, 3, 3, 3]));
        assert_eq!(arms('└'), Some([0, 1, 1, 0]));
        assert_eq!(arms('╿'), Some([0, 0, 2, 1]));
        assert_eq!(arms('╭'), None);
    }

    #[test]
    fn everything_marked_as_drawn_has_a_shape() {
        for c in ('\u{2500}'..='\u{259f}').chain(['\u{e0b0}', '\u{e0b2}']) {
            assert_eq!(is_drawn(c), shape(c, 0.0, 14.0, 29.0, 1, 0.0).is_some(), "{c}");
        }
    }

    #[test]
    fn quadrants() {
        let s = |c| shape(c, 0.0, 10.0, 20.0, 1, 1.0).unwrap().path;
        assert_eq!(s('▖'), "M0 10h5v10h-5z");
        assert_eq!(s('▝'), "M5 0h5v10h-5z");
        assert_eq!(s('▚'), "M0 0h5v10h-5zM5 10h5v10h-5z");
        assert_eq!(s('▟').matches('M').count(), 3);
    }

    #[test]
    fn runs_merge() {
        assert_eq!(shape('█', 0.0, 10.0, 20.0, 3, 1.0).unwrap().path, "M0 0h30v20h-30z");
        assert_eq!(shape('─', 0.0, 10.0, 20.0, 4, 1.0).unwrap().path, "M0 9.5h40v1h-40z");
    }
    #[test]
    fn lines_reach_into_the_row_below() {
        let s = |c| shape(c, 30.0, 10.0, 20.0, 1, 1.0).unwrap().path;
        assert_eq!(s('│'), "M34.5 0h1v10h-1zM34.5 10h1v11h-1z");
        assert_eq!(s('┘'), "M30 9.5h5.5v1h-5.5zM34.5 0h1v10.5h-1z");
        assert!(s('╭').starts_with("M34.5 21V") && s('╭').contains("H40"));
    }
}
