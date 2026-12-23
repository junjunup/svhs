//! Reading and writing asciinema recordings (asciicast v2 and v3).

use crate::config::Config;
use crate::record::Recording;
use crate::screen::{self, Rows};
use crate::vt::{Event, Splitter};
use anyhow::{Context, Result, anyhow, bail};
use avt::Terminal;
use serde_json::{Value, json};

/// Pauses longer than this are cut, unless the recording sets its own limit.
const IDLE_LIMIT: f64 = 3.0;

pub fn read(src: &str, cfg: &mut Config) -> Result<Recording> {
    let mut lines = src.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#'));
    let head: Value =
        serde_json::from_str(lines.next().unwrap_or_default()).context("this is not an asciicast file")?;
    let version = head["version"].as_u64().unwrap_or(0);
    let term = if version == 3 { &head["term"] } else { &head };
    let (w, h) = if version == 3 { ("cols", "rows") } else { ("width", "height") };
    if !(2..=3).contains(&version) {
        bail!("asciicast version {version} is not supported, only 2 and 3");
    }
    let size = |k: &str| term[k].as_u64().filter(|n| (1..=1000).contains(n)).map(|n| n as usize);
    let (cols, rows) = (size(w).context("no terminal width")?, size(h).context("no terminal height")?);
    cfg.columns.get_or_insert(cols);
    cfg.rows.get_or_insert(rows);
    let limit = head["idle_time_limit"].as_f64().unwrap_or(IDLE_LIMIT);

    let mut t = Terminal::with_scrollback(cols, rows, Some(0)).map_err(|e| anyhow!("{e}"))?;
    let mut interned = Rows::default();
    let mut frames = Vec::new();
    let mut split = Splitter::default();
    let fps = cfg.framerate;
    let (mut now, mut last, mut sync) = (0.0f64, 0.0f64, false);
    let mut tick = 0u64;
    for (n, line) in lines.enumerate() {
        let e: Value = serde_json::from_str(line).with_context(|| format!("event {} is damaged", n + 1))?;
        let (Some(at), Some(kind), Some(data)) = (e[0].as_f64(), e[1].as_str(), e[2].as_str()) else {
            continue;
        };
        // Version 3 stores the time since the previous event.
        let wait = if version == 3 { at } else { at - last };
        last = at;
        now += wait.clamp(0.0, limit);
        if kind != "o" {
            continue;
        }
        let next = (now * fps as f64 + 1e-6) as u64;
        if next != tick && !sync {
            frames.push(screen::capture(&t, &mut interned, tick, 0));
        }
        tick = next;
        for event in split.push(data.as_bytes()) {
            match event {
                Event::Text(s) => t.feed(s.as_str()),
                Event::Sync(on) => sync = on,
                Event::Ask(_) => {}
            }
        }
    }
    frames.push(screen::capture(&t, &mut interned, tick, 0));
    frames.dedup_by(|b, a| a.rows == b.rows && a.cursor == b.cursor);
    Ok(Recording {
        frames,
        rows: interned,
        // Rest on the last frame before looping.
        end: tick + 2 * fps as u64,
        fps,
        cols,
        height: rows,
        transcript: Vec::new(),
        output: Vec::new(),
        screenshots: Vec::new(),
    })
}

pub fn write(rec: &Recording) -> String {
    let head = json!({"version": 2, "width": rec.cols, "height": rec.height});
    let mut out = format!("{head}\n");
    for (t, s) in &rec.output {
        out += &json!([(t * 1e6).round() / 1e6, "o", s]).to_string();
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_versions() {
        let v2 = "{\"version\":2,\"width\":10,\"height\":2}\n[0.5,\"o\",\"a\"]\n[1.0,\"i\",\"x\"]\n[1.5,\"o\",\"b\"]\n";
        let v3 = "{\"version\":3,\"term\":{\"cols\":10,\"rows\":2}}\n[0.5,\"o\",\"a\"]\n[1.0,\"o\",\"b\"]\n";
        for src in [v2, v3] {
            let r = read(src, &mut Config::default()).unwrap();
            assert_eq!(r.frames.iter().map(|f| f.at).collect::<Vec<_>>(), [0, 25, 75]);
            assert_eq!((r.cols, r.height), (10, 2));
        }
    }

    #[test]
    fn long_pauses_are_cut() {
        let src = "{\"version\":2,\"width\":10,\"height\":2}\n[0,\"o\",\"a\"]\n[60,\"o\",\"b\"]\n";
        assert_eq!(read(src, &mut Config::default()).unwrap().frames[1].at, 150);
    }

    #[test]
    fn rejects_other_files() {
        assert!(read("hello", &mut Config::default()).is_err());
        assert!(read("{\"version\":1}", &mut Config::default()).is_err());
    }
}
