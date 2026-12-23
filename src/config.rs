//! Settings of a tape, with the defaults VHS uses.

use crate::font;
use crate::tape::{Command, Line};
use crate::theme::{self, Theme};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Config {
    pub shell: String,
    pub font_family: Option<String>,
    pub font_size: f64,
    pub framerate: u32,
    pub playback_speed: f64,
    pub width: f64,
    pub height: f64,
    pub columns: Option<usize>,
    pub rows: Option<usize>,
    pub letter_spacing: f64,
    pub line_height: f64,
    pub typing_speed: Duration,
    pub padding: f64,
    pub margin: f64,
    pub margin_fill: Option<String>,
    pub window_bar: Option<String>,
    pub window_bar_size: f64,
    pub border_radius: f64,
    pub loop_offset: f64,
    pub cursor_blink: bool,
    pub wait_timeout: Duration,
    pub wait_pattern: String,
    pub theme: Theme,
    // Settings only svhs has.
    pub light_theme: Option<Theme>,
    pub fonts: Vec<PathBuf>,
    pub ignore: Vec<String>,
    pub warnings: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            shell: if cfg!(windows) { "powershell" } else { "bash" }.into(),
            font_family: None,
            font_size: 22.0,
            framerate: 50,
            playback_speed: 1.0,
            width: 1200.0,
            height: 600.0,
            columns: None,
            rows: None,
            letter_spacing: 1.0,
            line_height: 1.0,
            typing_speed: Duration::from_millis(50),
            padding: 60.0,
            margin: 0.0,
            margin_fill: None,
            window_bar: None,
            window_bar_size: 30.0,
            border_radius: 0.0,
            loop_offset: 0.0,
            cursor_blink: true,
            wait_timeout: Duration::from_secs(15),
            wait_pattern: ">$".into(),
            theme: Theme::default(),
            light_theme: None,
            fonts: Vec::new(),
            ignore: Vec::new(),
            warnings: Vec::new(),
        }
    }
}

/// Where everything goes, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub cols: usize,
    pub rows: usize,
    pub cell_w: f64,
    pub cell_h: f64,
    /// The whole picture.
    pub width: f64,
    pub height: f64,
    /// Top left corner of the first cell.
    pub x: f64,
    pub y: f64,
}

impl Config {
    pub fn from_tape(tape: &[Line]) -> Result<Config> {
        let mut c = Config::default();
        let mut started = false;
        for l in tape {
            match &l.command {
                Command::Set(k, v) if !started => c.set(k, v).with_context(|| format!("line {}", l.line))?,
                Command::Pragma(k, v) => c.pragma(k, v).with_context(|| format!("line {}", l.line))?,
                Command::Set(k, _) if k != "TypingSpeed" => c
                    .warnings
                    .push(format!("line {}: Set {k} comes after the first action, so it is ignored", l.line)),
                Command::Output(_) | Command::Require(_) | Command::Env(..) | Command::Set(..) => {}
                _ => started = true,
            }
        }
        if c.framerate == 0 || c.playback_speed <= 0.0 || c.font_size <= 0.0 || c.line_height <= 0.0 {
            bail!("Framerate, PlaybackSpeed, FontSize and LineHeight must be above zero");
        }
        Ok(c)
    }

    fn set(&mut self, k: &str, v: &str) -> Result<()> {
        let n = || v.parse::<f64>().with_context(|| format!("{k} needs a number"));
        match k {
            "Shell" => self.shell = v.into(),
            "FontFamily" => self.font_family = Some(v.into()),
            "FontSize" => self.font_size = n()?,
            "Framerate" => self.framerate = n()? as u32,
            "PlaybackSpeed" => self.playback_speed = n()?,
            "Width" => self.width = n()?,
            "Height" => self.height = n()?,
            "Columns" => self.columns = Some(n()? as usize),
            "Rows" => self.rows = Some(n()? as usize),
            "LetterSpacing" => self.letter_spacing = n()?,
            "LineHeight" => self.line_height = n()?,
            "TypingSpeed" => self.typing_speed = Duration::from_secs_f64(n()?),
            "Padding" => self.padding = n()?,
            "Margin" => self.margin = n()?,
            "MarginFill" => match theme::color(v) {
                Ok(c) => self.margin_fill = Some(c),
                Err(_) => {
                    self.warnings.push(format!("MarginFill {v}: only colors work, not images"));
                    self.margin_fill = Some("none".into());
                }
            },
            "WindowBar" => self.window_bar = (!v.is_empty()).then(|| v.into()),
            "WindowBarSize" => self.window_bar_size = n()?,
            "BorderRadius" => self.border_radius = n()?,
            "LoopOffset" => self.loop_offset = n()?,
            "CursorBlink" => self.cursor_blink = v == "true",
            "WaitTimeout" => self.wait_timeout = Duration::from_secs_f64(n()?),
            "WaitPattern" => self.wait_pattern = v.into(),
            "Theme" => self.theme = theme::find(v)?,
            _ => bail!("unknown setting {k}"),
        }
        Ok(())
    }

    fn pragma(&mut self, k: &str, v: &str) -> Result<()> {
        match k {
            "light-theme" => self.light_theme = Some(theme::find(v)?),
            "font" => self.fonts.push(v.into()),
            "ignore" => {
                regex::Regex::new(v).with_context(|| format!("invalid pattern {v}"))?;
                self.ignore.push(v.into());
            }
            _ => bail!("unknown svhs option {k}; known ones are light-theme, font and ignore"),
        }
        Ok(())
    }

    fn outer_margin(&self) -> f64 {
        if self.margin_fill.is_some() { self.margin } else { 0.0 }
    }

    fn bar(&self) -> f64 {
        if self.window_bar.is_some() { self.window_bar_size } else { 0.0 }
    }

    pub fn window(&self, g: &Grid) -> (f64, f64, f64, f64) {
        let m = self.outer_margin();
        (m, m, g.width - 2.0 * m, g.height - 2.0 * m)
    }

    /// Fits the terminal into the picture the way VHS does, so a tape gets the
    /// same number of columns and rows in both.
    pub fn grid(&self) -> Grid {
        let size = self.font_size;
        // The nudge keeps 0.6 * 35 at 21 instead of 20.999...
        let cell_w = ((font::ADVANCE * size + 1e-6).floor() + self.letter_spacing.round()).max(1.0);
        let char_h = (font::ASCENT * size).round() + ((font::HEIGHT - font::ASCENT) * size).round();
        let cell_h = (char_h * self.line_height).floor().max(1.0);
        let edge = 2.0 * (self.padding + self.outer_margin());
        let (inner_w, inner_h) = (self.width - edge, self.height - edge - self.bar());
        // VHS leaves room for a scrollbar and a small inset.
        let cols = self.columns.unwrap_or(((inner_w - 25.0) / cell_w).max(2.0) as usize).max(2);
        let rows = self.rows.unwrap_or(((inner_h - 10.0) / cell_h).max(1.0) as usize).max(1);
        let inner_w = if self.columns.is_some() { cols as f64 * cell_w } else { inner_w };
        let inner_h = if self.rows.is_some() { rows as f64 * cell_h } else { inner_h };
        Grid {
            cols,
            rows,
            cell_w,
            cell_h,
            width: inner_w + edge,
            height: inner_h + edge + self.bar(),
            // What is left over goes around the terminal evenly.
            x: self.outer_margin() + self.padding + ((inner_w - cols as f64 * cell_w) / 2.0).max(0.0).floor(),
            y: self.outer_margin()
                + self.bar()
                + self.padding
                + ((inner_h - rows as f64 * cell_h) / 2.0).max(0.0).floor(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn cfg(s: &str) -> Result<Config> {
        Config::from_tape(&crate::tape::parse(s, Path::new(".")).unwrap())
    }

    #[test]
    fn default_grid_matches_vhs() {
        let g = Config::default().grid();
        assert_eq!((g.cols, g.rows, g.cell_w, g.cell_h), (75, 16, 14.0, 29.0));
    }

    #[test]
    fn cell_sizes_round_like_vhs() {
        for (size, w, h) in [(10.0, 7.0, 13.0), (18.0, 11.0, 23.0), (32.0, 20.0, 43.0), (35.0, 22.0, 47.0)] {
            let g = Config { font_size: size, ..Config::default() }.grid();
            assert_eq!((g.cell_w, g.cell_h), (w, h), "size {size}");
        }
    }

    #[test]
    fn columns_and_rows_size_the_picture() {
        let c = cfg("Set Columns 80\nSet Rows 24\nSet Padding 10").unwrap();
        let g = c.grid();
        assert_eq!((g.cols, g.rows, g.width, g.height), (80, 24, 1140.0, 716.0));
    }

    #[test]
    fn settings_after_the_first_action_only_warn() {
        let c = cfg("Set FontSize 30\nEnter\nSet FontSize 10\nSet TypingSpeed 1ms").unwrap();
        assert_eq!((c.font_size, c.warnings.len()), (30.0, 1));
        assert_eq!(c.typing_speed, Duration::from_millis(50));
    }
}
