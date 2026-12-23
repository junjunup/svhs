//! Runs a tape in a pseudo terminal and collects the frames.

use crate::screen::{self, Frame, Rows};
use crate::tape::{Command, Key, Line, Mods};
use crate::theme::Theme;
use crate::vt::{Event, Query, Splitter};
use crate::{config::Config, keys};
use anyhow::{Context, Result, anyhow, bail};
use avt::Terminal;
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use regex::Regex;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

pub struct Recording {
    pub frames: Vec<Frame>,
    pub rows: Rows,
    /// Length in ticks.
    pub end: u64,
    pub fps: u32,
    pub cols: usize,
    pub height: usize,
    /// The screen at the end of each pause, for `svhs check`.
    pub transcript: Vec<Vec<String>>,
    /// Raw output with timestamps in seconds, for asciicast export.
    pub output: Vec<(f64, String)>,
    pub screenshots: Vec<(PathBuf, Frame)>,
}

/// Output that arrives this close together belongs to one redraw. Showing it
/// halfway would make screens tear, more so on a busy machine.
const BURST_GAP: Duration = Duration::from_millis(5);
/// A program that never pauses still gets a new frame this often.
const BURST_MAX: Duration = Duration::from_millis(40);

struct Recorder<'a> {
    term: Terminal,
    split: Splitter,
    rx: Receiver<Vec<u8>>,
    pty: Box<dyn Write + Send>,
    theme: &'a Theme,
    rows: Rows,
    frames: Vec<Frame>,
    fps: u32,
    /// Recorded time so far. It stands still while hidden.
    clock: Duration,
    visible: bool,
    dirty: bool,
    syncing: bool,
    tick: u64,
    burst_start: Duration,
    burst_end: Duration,
    scrolled: usize,
    /// The program is gone.
    ended: bool,
    transcript: Vec<Vec<String>>,
    /// Whether the tape paused since the last key.
    paused: bool,
    /// Whether that pause was long enough for all output to arrive.
    settled: bool,
    output: Vec<(f64, String)>,
}

/// Answers a program's question about the terminal.
fn answer(q: &Query, term: &Terminal, theme: &Theme) -> String {
    let rgb = |hex: &str| {
        let h = hex.trim_start_matches('#');
        let full = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
        [0, 2, 4].map(|i| full[i..i + 2].repeat(2)).join("/")
    };
    match q {
        Query::CursorPosition => {
            let c = term.cursor();
            format!("\x1b[{};{}R", c.row + 1, c.col + 1)
        }
        Query::Status => "\x1b[0n".into(),
        Query::PrimaryAttributes => "\x1b[?62;22c".into(),
        Query::SecondaryAttributes => "\x1b[>1;10;0c".into(),
        Query::Version => concat!("\x1bP>|svhs ", env!("CARGO_PKG_VERSION"), "\x1b\\").into(),
        Query::Foreground => format!("\x1b]10;rgb:{}\x1b\\", rgb(&theme.foreground)),
        Query::Background => format!("\x1b]11;rgb:{}\x1b\\", rgb(&theme.background)),
        Query::KittyKeyboard => "\x1b[?0u".into(),
        Query::SyncSupport => "\x1b[?2026;2$y".into(),
    }
}

impl Recorder<'_> {
    fn tick_at(&self, t: Duration) -> u64 {
        (t.as_secs_f64() * self.fps as f64 + 1e-6) as u64
    }

    /// Records the current screen, if it changed.
    fn commit(&mut self) {
        if !self.dirty || self.syncing || !self.visible {
            return;
        }
        self.dirty = false;
        let frame = screen::capture(&self.term, &mut self.rows, self.tick, self.scrolled);
        match self.frames.last_mut() {
            Some(last) if last.rows == frame.rows && last.cursor == frame.cursor => {}
            Some(last) if last.at == frame.at => *last = frame,
            _ => self.frames.push(frame),
        }
    }

    fn receive(&mut self, data: &[u8], t: Duration) {
        let same_burst = self.burst_end > Duration::ZERO
            && t.saturating_sub(self.burst_end) < BURST_GAP
            && t.saturating_sub(self.burst_start) < BURST_MAX;
        self.burst_end = t;
        if !same_burst {
            self.burst_start = t;
            let tick = self.tick_at(t);
            if tick != self.tick {
                self.commit();
                self.tick = tick;
            }
        }
        for event in self.split.push(data) {
            match event {
                Event::Text(s) => {
                    self.term.feed(s.as_str());
                    self.dirty = true;
                    if self.visible {
                        self.output.push((t.as_secs_f64(), s));
                    }
                }
                Event::Sync(on) => {
                    self.syncing = on;
                    if !on {
                        self.commit();
                    }
                }
                Event::Ask(q) => {
                    let reply = answer(&q, &self.term, self.theme);
                    let _ = self.pty.write_all(reply.as_bytes());
                    let _ = self.pty.flush();
                }
            }
        }
    }

    /// Lets the program run for `d`. Scripted pauses last exactly as long as the
    /// tape says, so recording twice gives the same timing.
    fn run_for(&mut self, d: Duration) {
        let (start, base) = (Instant::now(), self.clock);
        while !self.ended {
            let left = d.saturating_sub(start.elapsed());
            match self.rx.recv_timeout(left) {
                Ok(data) => {
                    let t = if self.visible { base + start.elapsed().min(d) } else { base };
                    self.receive(&data, t);
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => self.ended = true,
            }
        }
        if self.visible && !self.ended {
            self.clock = base + d;
        }
    }

    fn run_until(&mut self, timeout: Duration, done: impl Fn(&Terminal) -> bool) -> bool {
        let start = Instant::now();
        while !done(&self.term) {
            if self.ended {
                return true;
            }
            if start.elapsed() >= timeout {
                return false;
            }
            self.run_for(Duration::from_millis(10));
        }
        true
    }

    fn send(&mut self, bytes: &[u8]) {
        // The reaction to a key is a redraw of its own.
        self.burst_start = Duration::ZERO;
        self.burst_end = Duration::ZERO;
        if self.scrolled > 0 {
            self.scrolled = 0;
            self.dirty = true;
        }
        let _ = self.pty.write_all(bytes);
        let _ = self.pty.flush();
    }

    fn press(&mut self, key: &Key, mods: Mods) {
        let bytes = keys::encode(key, mods, self.term.cursor_key_app_mode());
        self.send(&bytes);
    }

    fn type_char(&mut self, c: char) {
        match keys::typed(c) {
            Some(key) => self.press(&key, Mods::default()),
            None => self.send(c.to_string().as_bytes()),
        }
    }

    /// Waits until the program has nothing more to say, or for 100 ms.
    fn settle(&mut self) {
        let mut quiet = 0;
        for _ in 0..10 {
            let last = self.burst_end;
            self.run_for(Duration::from_millis(10));
            quiet = if self.burst_end == last { quiet + 1 } else { 0 };
            if quiet == 2 || self.ended {
                return;
            }
        }
    }

    /// Keeps the screen for `svhs check`. This happens after a pause and right
    /// before the next key, never while output may still be on its way: a slower
    /// computer has to end up with the same screens.
    fn note_screen(&mut self) {
        if !self.visible {
            return;
        }
        if !self.settled {
            self.settle();
        }
        let text = screen::text(&self.term);
        if !text.is_empty() && self.transcript.last() != Some(&text) {
            self.transcript.push(text);
        }
    }
}

fn find_program(name: &str) -> bool {
    let path = std::path::Path::new(name);
    if path.components().count() > 1 {
        return path.exists();
    }
    let exts: &[&str] = if cfg!(windows) { &["", ".exe", ".cmd", ".bat"] } else { &[""] };
    std::env::var_os("PATH").is_some_and(|p| {
        std::env::split_paths(&p).any(|d| exts.iter().any(|e| d.join(format!("{name}{e}")).is_file()))
    })
}

fn shell(name: &str) -> Result<CommandBuilder> {
    const PROMPT: &str = r"\[\e[38;2;90;86;224m\]> \[\e[0m\]";
    let (argv, env): (Vec<&str>, Vec<(&str, &str)>) = match name {
        "bash" => (
            vec!["bash", "--noprofile", "--norc", "--login", "+o", "history"],
            vec![("PS1", PROMPT), ("BASH_SILENCE_DEPRECATION_WARNING", "1")],
        ),
        "zsh" => (
            vec!["zsh", "--histnostore", "--no-rcs"],
            vec![("PROMPT", "%F{#5B56E0}> %F{reset_color}"), ("PROMPT_EOL_MARK", "")],
        ),
        "fish" => (
            vec![
                "fish",
                "--login",
                "--no-config",
                "--private",
                "-C",
                "function fish_greeting; end",
                "-C",
                "function fish_prompt; set_color 5B56E0; echo -n '> '; set_color normal; end",
            ],
            vec![],
        ),
        "powershell" | "pwsh" => (
            vec![
                name,
                "-NoLogo",
                "-NoExit",
                "-NoProfile",
                "-Command",
                "Set-PSReadLineOption -HistorySaveStyle SaveNothing; function prompt { Write-Host '>' -NoNewLine -ForegroundColor Blue; return ' ' }",
            ],
            vec![],
        ),
        "cmd" => (vec!["cmd.exe", "/k", "prompt=^> "], vec![]),
        "nu" => (
            vec![
                "nu",
                "--execute",
                "$env.PROMPT_COMMAND = {'\x1b[38;2;91;86;224m>\x1b[m '}; $env.PROMPT_COMMAND_RIGHT = {''}",
            ],
            vec![],
        ),
        "osh" => (vec!["osh", "--norc"], vec![("PS1", PROMPT)]),
        "xonsh" => (vec!["xonsh", "--no-rc", "-D", "PROMPT=\x1b[38;2;91;86;224m>\x1b[m "], vec![]),
        _ => bail!("unknown shell {name}"),
    };
    if !find_program(argv[0]) {
        bail!("{} is not installed", argv[0]);
    }
    let mut cmd = CommandBuilder::new(argv[0]);
    cmd.args(&argv[1..]);
    for (k, v) in env {
        cmd.env(k, v);
    }
    Ok(cmd)
}

pub fn record(tape: &[Line], cfg: &Config) -> Result<Recording> {
    for l in tape {
        if let Command::Require(p) = &l.command
            && !find_program(p)
        {
            bail!("line {}: this tape requires {p}, which is not installed", l.line);
        }
    }
    let grid = cfg.grid();
    let size = PtySize { rows: grid.rows as u16, cols: grid.cols as u16, pixel_width: 0, pixel_height: 0 };
    let pair = native_pty_system().openpty(size).context("could not open a pseudo terminal")?;
    let mut cmd = shell(&cfg.shell)?;
    cmd.cwd(std::env::current_dir()?);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("VHS_RECORD", "true");
    cmd.env_remove("NO_COLOR");
    // Without a UTF-8 locale, shells garble anything beyond ASCII. CI often has none.
    let set = |k: &str| std::env::var(k).is_ok_and(|v| !v.is_empty());
    if !cfg!(windows) && !["LC_ALL", "LC_CTYPE", "LANG"].into_iter().any(set) {
        cmd.env("LANG", if cfg!(target_os = "macos") { "en_US.UTF-8" } else { "C.UTF-8" });
    }
    for l in tape {
        if let Command::Env(k, v) = &l.command {
            cmd.env(k, v);
        }
    }
    let mut child = pair.slave.spawn_command(cmd).context("could not start the shell")?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader()?;
    let writer = pair.master.take_writer()?;
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 65536];
        while let Ok(n @ 1..) = reader.read(&mut buf) {
            if tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    let mut r = Recorder {
        term: Terminal::with_scrollback(grid.cols, grid.rows, Some(10_000)).map_err(|e| anyhow!("{e}"))?,
        split: Splitter::default(),
        rx,
        pty: writer,
        theme: &cfg.theme,
        rows: Rows::default(),
        frames: Vec::new(),
        fps: cfg.framerate,
        clock: Duration::ZERO,
        visible: false,
        dirty: true,
        syncing: false,
        tick: 0,
        burst_start: Duration::ZERO,
        burst_end: Duration::ZERO,
        scrolled: 0,
        ended: false,
        transcript: Vec::new(),
        paused: false,
        settled: false,
        output: Vec::new(),
    };

    // Wait for the prompt before the first frame.
    r.run_until(Duration::from_secs(5), |t| !screen::text(t).is_empty());
    r.run_for(Duration::from_millis(100));
    r.visible = true;

    let result = play(&mut r, tape, cfg);
    let _ = child.kill();
    let _ = child.wait();
    let screenshots = result?;

    r.syncing = false;
    r.commit();
    let end = r.tick_at(r.clock).max(r.frames.last().map_or(0, |f| f.at)) + 1;
    if r.frames.is_empty() {
        bail!("nothing was recorded: the whole tape is hidden");
    }
    Ok(Recording {
        frames: r.frames,
        rows: r.rows,
        end,
        fps: cfg.framerate,
        cols: grid.cols,
        height: grid.rows,
        transcript: r.transcript,
        output: r.output,
        screenshots,
    })
}

fn play(r: &mut Recorder, tape: &[Line], cfg: &Config) -> Result<Vec<(PathBuf, Frame)>> {
    let mut speed = cfg.typing_speed;
    let mut started = false;
    let mut clipboard = String::new();
    let mut screenshots = Vec::new();
    for l in tape {
        if r.ended {
            break;
        }
        if l.command.changes_screen() {
            if r.paused {
                r.note_screen();
            }
            (r.paused, r.settled) = (false, false);
        }
        match &l.command {
            Command::Output(_) | Command::Require(_) | Command::Env(..) | Command::Pragma(..) => {
                continue;
            }
            Command::Set(k, v) => {
                // The one setting that may change midway.
                if started && k == "TypingSpeed" {
                    speed = Duration::from_secs_f64(v.parse()?);
                }
                continue;
            }
            Command::Hide => {
                r.commit();
                r.visible = false;
            }
            Command::Show => {
                r.visible = true;
                r.dirty = true;
                r.tick = r.tick_at(r.clock);
            }
            Command::Type { text, speed: s } => {
                for c in text.chars() {
                    r.type_char(c);
                    r.run_for(s.unwrap_or(speed));
                }
            }
            Command::Key { key, speed: s, count } => {
                for _ in 0..*count {
                    r.press(key, Mods::default());
                    r.run_for(s.unwrap_or(speed));
                }
            }
            Command::Chord { key, mods } => {
                r.press(key, *mods);
                r.run_for(speed);
            }
            Command::Scroll { up, speed: s, count } => {
                for _ in 0..*count {
                    let max = r.term.screen().all_rows().count() - r.term.size().1;
                    r.scrolled = if *up { (r.scrolled + 1).min(max) } else { r.scrolled.saturating_sub(1) };
                    r.commit();
                    r.tick = r.tick_at(r.clock);
                    r.dirty = true;
                    r.run_for(s.unwrap_or(speed));
                }
            }
            Command::Sleep(d) => {
                r.run_for(*d);
                if *d >= Duration::from_millis(250) {
                    (r.paused, r.settled) = (true, true);
                }
            }
            Command::Wait { screen: whole, timeout, pattern } => {
                let source = pattern.as_deref().unwrap_or(&cfg.wait_pattern);
                let re = Regex::new(source)?;
                let limit = timeout.unwrap_or(cfg.wait_timeout);
                let found = r.run_until(limit, |t| {
                    if *whole {
                        return re.is_match(&screen::text(t).join("\n"));
                    }
                    let row = t.screen().row(t.cursor().row).map(|r| r.text()).unwrap_or_default();
                    re.is_match(row.trim_end())
                });
                if !found {
                    bail!(
                        "line {}: gave up after {:?} waiting for /{source}/; the screen was:\n{}",
                        l.line,
                        limit,
                        screen::text(&r.term).join("\n")
                    );
                }
                (r.paused, r.settled) = (true, false);
            }
            Command::Screenshot(path) => {
                let f = screen::capture(&r.term, &mut r.rows, 0, r.scrolled);
                screenshots.push((path.clone(), f));
            }
            Command::Copy(s) => clipboard = s.clone(),
            Command::Paste => {
                let text = clipboard.clone();
                text.chars().for_each(|c| r.type_char(c));
                r.run_for(speed);
            }
        }
        started = true;
    }
    r.note_screen();
    Ok(screenshots)
}
