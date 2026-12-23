//! Lexer and parser for the VHS `.tape` language.
//!
//! The grammar follows charmbracelet/vhs so existing tapes work unchanged.
//! Settings only svhs understands live in `# svhs:` comments, which VHS
//! ignores, so a tape stays valid for both tools.

use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Word(String),
    Number(String),
    Str(String),
    Regex(String),
    Json(String),
    Sym(char),
    Comment(String),
}

#[derive(Debug, Clone)]
struct Token {
    tok: Tok,
    line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Backspace,
    Delete,
    Insert,
    Down,
    Enter,
    Escape,
    Left,
    PageDown,
    PageUp,
    Right,
    Space,
    Tab,
    Up,
    Home,
    End,
    Char(char),
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Output(PathBuf),
    Require(String),
    Set(String, String),
    Env(String, String),
    Type {
        text: String,
        speed: Option<Duration>,
    },
    Key {
        key: Key,
        speed: Option<Duration>,
        count: u32,
    },
    Chord {
        key: Key,
        mods: Mods,
    },
    Scroll {
        up: bool,
        speed: Option<Duration>,
        count: u32,
    },
    Sleep(Duration),
    Wait {
        screen: bool,
        timeout: Option<Duration>,
        pattern: Option<String>,
    },
    Hide,
    Show,
    Screenshot(PathBuf),
    Copy(String),
    Paste,
    /// `# svhs: <name> <value>`
    Pragma(String, String),
}

impl Command {
    /// Whether the picture moves on: a key is pressed, or recording stops.
    pub fn changes_screen(&self) -> bool {
        use Command::*;
        matches!(self, Type { .. } | Key { .. } | Chord { .. } | Scroll { .. } | Paste | Hide)
    }
}

#[derive(Debug, Clone)]
pub struct Line {
    pub command: Command,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

pub const SETTINGS: &[&str] = &[
    "Shell",
    "FontFamily",
    "FontSize",
    "Framerate",
    "PlaybackSpeed",
    "Height",
    "Width",
    "Rows",
    "Columns",
    "LetterSpacing",
    "LineHeight",
    "TypingSpeed",
    "Padding",
    "Theme",
    "LoopOffset",
    "MarginFill",
    "Margin",
    "WindowBar",
    "WindowBarSize",
    "BorderRadius",
    "CursorBlink",
    "WaitTimeout",
    "WaitPattern",
];

fn lex(input: &str) -> Vec<Token> {
    let c: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let (mut i, mut line) = (0, 1);
    let is_nl = |ch: char| ch == '\n' || ch == '\r';
    while i < c.len() {
        let ch = c[i];
        let start = line;
        let tok = match ch {
            '\n' => {
                line += 1;
                i += 1;
                continue;
            }
            ' ' | '\t' | '\r' => {
                i += 1;
                continue;
            }
            '#' => {
                let from = i + 1;
                while i < c.len() && !is_nl(c[i]) {
                    i += 1;
                }
                Tok::Comment(c[from..i].iter().collect())
            }
            '"' | '\'' | '`' => {
                let from = i + 1;
                i += 1;
                while i < c.len() && c[i] != ch && !is_nl(c[i]) {
                    i += 1;
                }
                let s = c[from..i].iter().collect();
                i += 1;
                Tok::Str(s)
            }
            '/' => {
                let from = i + 1;
                i += 1;
                while i < c.len() && !is_nl(c[i]) && c[i] != '/' {
                    i += if c[i] == '\\' { 2 } else { 1 };
                }
                let to = i.min(c.len());
                i += 1;
                Tok::Regex(c[from..to].iter().collect())
            }
            '{' => {
                let from = i;
                while i < c.len() && c[i] != '}' {
                    if c[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
                i = (i + 1).min(c.len());
                Tok::Json(c[from..i].iter().collect())
            }
            _ if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|n| n.is_ascii_digit())) => {
                let from = i;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                    i += 1;
                }
                Tok::Number(c[from..i].iter().collect())
            }
            _ if ch.is_ascii_alphabetic() || ch == '.' => {
                let from = i;
                while i < c.len() && (c[i].is_ascii_alphanumeric() || "._-/%".contains(c[i])) {
                    i += 1;
                }
                Tok::Word(c[from..i].iter().collect())
            }
            _ => {
                i += 1;
                Tok::Sym(ch)
            }
        };
        out.push(Token { tok, line: start });
    }
    out
}

fn key_named(name: &str) -> Option<Key> {
    Some(match name {
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Insert" => Key::Insert,
        "Down" => Key::Down,
        "Enter" => Key::Enter,
        "Escape" => Key::Escape,
        "Left" => Key::Left,
        "PageDown" => Key::PageDown,
        "PageUp" => Key::PageUp,
        "Right" => Key::Right,
        "Space" => Key::Space,
        "Tab" => Key::Tab,
        "Up" => Key::Up,
        "Home" => Key::Home,
        "End" => Key::End,
        _ => return None,
    })
}

/// Words that start a command. Anything else may be typed without quotes.
fn is_keyword(word: &str) -> bool {
    const COMMANDS: &[&str] = &[
        "Output",
        "Require",
        "Set",
        "Env",
        "Type",
        "Ctrl",
        "Alt",
        "Shift",
        "ScrollUp",
        "ScrollDown",
        "Sleep",
        "Wait",
        "Hide",
        "Show",
        "Screenshot",
        "Copy",
        "Paste",
        "Source",
    ];
    COMMANDS.contains(&word) || key_named(word).is_some()
}

struct Parser<'a> {
    toks: Vec<Token>,
    i: usize,
    dir: &'a Path,
    depth: usize,
    out: Vec<Line>,
    errors: Vec<ParseError>,
}

type Res<T> = Result<T, String>;

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i).map(|t| &t.tok)
    }

    /// The next token, if it is on the same line as the command.
    fn arg(&mut self, line: usize) -> Option<Tok> {
        let t = self.toks.get(self.i)?;
        if t.line != line {
            return None;
        }
        self.i += 1;
        Some(t.tok.clone())
    }

    fn text(&mut self, line: usize, what: &str) -> Res<String> {
        match self.arg(line) {
            Some(Tok::Str(s) | Tok::Word(s) | Tok::Number(s) | Tok::Json(s) | Tok::Regex(s)) => Ok(s),
            _ => Err(format!("expected {what}")),
        }
    }

    fn duration(&mut self) -> Res<Duration> {
        let Some(Tok::Number(n)) = self.peek().cloned() else {
            return Err("expected a time such as 500ms or 2s".into());
        };
        self.i += 1;
        let mut unit = "s".to_string();
        if let Some(Tok::Word(w)) = self.peek()
            && matches!(w.as_str(), "ms" | "s" | "m")
        {
            unit = w.clone();
            self.i += 1;
        }
        let n: f64 = n.parse().map_err(|_| format!("invalid number {n}"))?;
        Ok(Duration::from_secs_f64(match unit.as_str() {
            "ms" => n / 1000.0,
            "m" => n * 60.0,
            _ => n,
        }))
    }

    fn speed(&mut self) -> Res<Option<Duration>> {
        if self.peek() == Some(&Tok::Sym('@')) {
            self.i += 1;
            return self.duration().map(Some);
        }
        Ok(None)
    }

    fn count(&mut self, line: usize) -> Res<u32> {
        if let Some(Token { tok: Tok::Number(n), line: l }) = self.toks.get(self.i)
            && *l == line
        {
            let n = n.clone();
            self.i += 1;
            return n.parse().map_err(|_| format!("invalid repeat count {n}"));
        }
        Ok(1)
    }

    fn chord(&mut self, first: &str, line: usize) -> Res<Command> {
        let mut mods = Mods::default();
        let mut set = |m: &str| match m {
            "Ctrl" => mods.ctrl = true,
            "Alt" => mods.alt = true,
            "Shift" => mods.shift = true,
            _ => {}
        };
        set(first);
        let mut key = None;
        while self.peek() == Some(&Tok::Sym('+')) {
            self.i += 1;
            match self.arg(line) {
                Some(Tok::Word(w)) if matches!(w.as_str(), "Ctrl" | "Alt" | "Shift") => set(&w),
                Some(Tok::Word(w)) => {
                    let single = (w.chars().count() == 1).then(|| Key::Char(w.chars().next().unwrap()));
                    key = Some(single.or_else(|| key_named(&w)).ok_or(format!("unknown key {w}"))?);
                }
                Some(Tok::Number(n)) if n.len() == 1 => key = n.chars().next().map(Key::Char),
                Some(Tok::Sym(s)) => key = Some(Key::Char(s)),
                _ => return Err(format!("expected a key after {first}+")),
            }
        }
        let key = key.ok_or(format!("expected a key after {first}, as in {first}+C"))?;
        Ok(Command::Chord { key, mods })
    }

    fn set(&mut self, line: usize) -> Res<Command> {
        let name = self.text(line, "a setting name")?;
        if !SETTINGS.contains(&name.as_str()) {
            return Err(format!("unknown setting {name}"));
        }
        let value = match name.as_str() {
            "TypingSpeed" | "WaitTimeout" => format!("{}", self.duration()?.as_secs_f64()),
            _ => {
                let v = self.text(line, &format!("a value for {name}"))?;
                if name == "LoopOffset" && self.peek() == Some(&Tok::Sym('%')) {
                    self.i += 1;
                }
                v
            }
        };
        let numeric = [
            "FontSize",
            "Framerate",
            "PlaybackSpeed",
            "Height",
            "Width",
            "Rows",
            "Columns",
            "LetterSpacing",
            "LineHeight",
            "Padding",
            "Margin",
            "WindowBarSize",
            "BorderRadius",
        ];
        if numeric.contains(&name.as_str()) && value.parse::<f64>().is_err() {
            return Err(format!("{name} needs a number, got {value}"));
        }
        if name == "CursorBlink" && !matches!(value.as_str(), "true" | "false") {
            return Err("CursorBlink needs true or false".into());
        }
        if name == "WindowBar"
            && !matches!(value.as_str(), "" | "Colorful" | "ColorfulRight" | "Rings" | "RingsRight")
        {
            return Err(format!("{value} is not a window bar style"));
        }
        Ok(Command::Set(name, value))
    }

    fn command(&mut self, word: &str, line: usize) -> Res<Option<Command>> {
        if let Some(key) = key_named(word) {
            return Ok(Some(Command::Key { key, speed: self.speed()?, count: self.count(line)? }));
        }
        Ok(Some(match word {
            "Output" => Command::Output(self.text(line, "a file path after Output")?.into()),
            "Require" => Command::Require(self.text(line, "a program after Require")?),
            "Set" => self.set(line)?,
            "Env" => Command::Env(
                self.text(line, "a variable name after Env")?,
                self.text(line, "a value for the variable")?,
            ),
            "Type" => {
                let speed = self.speed()?;
                let mut parts = Vec::new();
                while let Some(Token { tok: Tok::Str(s) | Tok::Word(s), line: l }) = self.toks.get(self.i)
                    && *l == line
                    && !(matches!(self.peek(), Some(Tok::Word(_))) && is_keyword(s))
                {
                    parts.push(s.clone());
                    self.i += 1;
                }
                if parts.is_empty() {
                    return Err("Type expects a string".into());
                }
                Command::Type { text: parts.join(" "), speed }
            }
            "Ctrl" | "Alt" | "Shift" => self.chord(word, line)?,
            "ScrollUp" | "ScrollDown" => {
                Command::Scroll { up: word == "ScrollUp", speed: self.speed()?, count: self.count(line)? }
            }
            "Sleep" => Command::Sleep(self.duration()?),
            "Wait" => {
                let mut screen = false;
                if self.peek() == Some(&Tok::Sym('+')) {
                    self.i += 1;
                    match self.arg(line) {
                        Some(Tok::Word(w)) if w == "Screen" => screen = true,
                        Some(Tok::Word(w)) if w == "Line" => {}
                        _ => return Err("expected Wait+Screen or Wait+Line".into()),
                    }
                }
                let timeout = self.speed()?;
                let mut pattern = None;
                if let Some(Tok::Regex(r)) = self.peek().cloned() {
                    self.i += 1;
                    regex::Regex::new(&r).map_err(|e| format!("invalid pattern /{r}/: {e}"))?;
                    pattern = Some(r);
                }
                Command::Wait { screen, timeout, pattern }
            }
            "Hide" => Command::Hide,
            "Show" => Command::Show,
            "Screenshot" => Command::Screenshot(self.text(line, "a path after Screenshot")?.into()),
            "Copy" => Command::Copy(self.text(line, "text after Copy")?),
            "Paste" => Command::Paste,
            "Source" => {
                let path = self.dir.join(self.text(line, "a tape after Source")?);
                if self.depth >= 8 {
                    return Err("Source is nested too deeply".into());
                }
                let src = std::fs::read_to_string(&path)
                    .map_err(|e| format!("could not read {}: {e}", path.display()))?;
                match parse_at(&src, self.dir, self.depth + 1) {
                    // The outer tape decides where output goes.
                    Ok(lines) => self
                        .out
                        .extend(lines.into_iter().filter(|l| !matches!(l.command, Command::Output(_)))),
                    Err(e) => return Err(format!("in {}: {}", path.display(), e[0])),
                }
                return Ok(None);
            }
            _ => return Err(format!("unknown command {word}")),
        }))
    }

    fn run(&mut self) {
        while let Some(Token { tok, line }) = self.toks.get(self.i).cloned() {
            self.i += 1;
            let result = match &tok {
                Tok::Comment(c) => match c.trim().strip_prefix("svhs:") {
                    Some(p) => {
                        let (k, v) = p.trim().split_once(char::is_whitespace).unwrap_or((p.trim(), ""));
                        let v = v.trim().trim_matches('"');
                        Ok(Some(Command::Pragma(k.to_string(), v.to_string())))
                    }
                    None => Ok(None),
                },
                Tok::Word(w) => self.command(w, line),
                other => Err(format!("unexpected {}", describe(other))),
            };
            match result {
                Ok(Some(command)) => self.out.push(Line { command, line }),
                Ok(None) => {}
                Err(message) => {
                    self.errors.push(ParseError { line, message });
                    while self.toks.get(self.i).is_some_and(|t| t.line == line) {
                        self.i += 1;
                    }
                }
            }
        }
    }
}

fn describe(t: &Tok) -> String {
    match t {
        Tok::Word(s) | Tok::Number(s) => s.clone(),
        Tok::Str(s) => format!("string \"{s}\""),
        Tok::Regex(s) => format!("pattern /{s}/"),
        Tok::Json(_) => "JSON".into(),
        Tok::Sym(c) => format!("'{c}'"),
        Tok::Comment(_) => "comment".into(),
    }
}

fn parse_at(input: &str, dir: &Path, depth: usize) -> Result<Vec<Line>, Vec<ParseError>> {
    let mut p = Parser { toks: lex(input), i: 0, dir, depth, out: Vec::new(), errors: Vec::new() };
    p.run();
    if p.errors.is_empty() { Ok(p.out) } else { Err(p.errors) }
}

/// Parses a tape. `dir` is where `Source` paths are resolved from.
pub fn parse(input: &str, dir: &Path) -> Result<Vec<Line>, Vec<ParseError>> {
    parse_at(input, dir, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmds(s: &str) -> Vec<Command> {
        parse(s, Path::new(".")).unwrap().into_iter().map(|l| l.command).collect()
    }
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn typing_and_keys() {
        assert_eq!(
            cmds("Type@500ms \"hi\" 'there'\nEnter 2\nTab@1s 3\nBackspace"),
            vec![
                Command::Type { text: "hi there".into(), speed: Some(ms(500)) },
                Command::Key { key: Key::Enter, speed: None, count: 2 },
                Command::Key { key: Key::Tab, speed: Some(ms(1000)), count: 3 },
                Command::Key { key: Key::Backspace, speed: None, count: 1 },
            ]
        );
    }

    #[test]
    fn several_commands_may_share_a_line() {
        assert_eq!(
            cmds("Type \"ls\" Sleep 1 Enter\nType o"),
            vec![
                Command::Type { text: "ls".into(), speed: None },
                Command::Sleep(ms(1000)),
                Command::Key { key: Key::Enter, speed: None, count: 1 },
                Command::Type { text: "o".into(), speed: None },
            ]
        );
    }

    #[test]
    fn times_default_to_seconds() {
        assert_eq!(
            cmds("Sleep 2\nSleep .5\nSleep 100ms\nSleep 1m"),
            [2000, 500, 100, 60000].map(|n| Command::Sleep(ms(n))).to_vec()
        );
    }

    #[test]
    fn chords() {
        let ctrl = Mods { ctrl: true, ..Mods::default() };
        assert_eq!(cmds("Ctrl+C"), vec![Command::Chord { key: Key::Char('C'), mods: ctrl }]);
        assert_eq!(cmds("Ctrl+\\"), vec![Command::Chord { key: Key::Char('\\'), mods: ctrl }]);
        assert_eq!(
            cmds("Ctrl+Alt+Left"),
            vec![Command::Chord { key: Key::Left, mods: Mods { alt: true, ..ctrl } }]
        );
        assert_eq!(
            cmds("Alt+."),
            vec![Command::Chord { key: Key::Char('.'), mods: Mods { alt: true, ..Mods::default() } }]
        );
    }

    #[test]
    fn wait_forms() {
        assert_eq!(
            cmds(r"Wait+Screen@10ms /a\/b/"),
            vec![Command::Wait { screen: true, timeout: Some(ms(10)), pattern: Some(r"a\/b".into()) }]
        );
        assert_eq!(cmds("Wait"), vec![Command::Wait { screen: false, timeout: None, pattern: None }]);
    }

    #[test]
    fn settings() {
        assert_eq!(
            cmds(
                "Set TypingSpeed 75ms\nSet LoopOffset 50%\nSet Theme { \"name\": \"x\" }\nSet Theme \"Dracula\""
            ),
            vec![
                Command::Set("TypingSpeed".into(), "0.075".into()),
                Command::Set("LoopOffset".into(), "50".into()),
                Command::Set("Theme".into(), "{ \"name\": \"x\" }".into()),
                Command::Set("Theme".into(), "Dracula".into()),
            ]
        );
    }

    #[test]
    fn a_missing_argument_does_not_eat_the_next_line() {
        let e = parse("Type\nEnter\nSet FontSize\nEnter", Path::new(".")).unwrap_err();
        assert_eq!(e.iter().map(|e| e.line).collect::<Vec<_>>(), [1, 3]);
    }

    #[test]
    fn pragmas_are_comments_for_vhs() {
        assert_eq!(
            cmds("# svhs: light-theme \"GitHub Light\"\n# plain comment"),
            vec![Command::Pragma("light-theme".into(), "GitHub Light".into())]
        );
    }

    #[test]
    fn errors_carry_line_numbers() {
        let e = parse("Enter\nFoo\nSet Nope 1", Path::new(".")).unwrap_err();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].to_string(), "line 2: unknown command Foo");
        assert_eq!(e[1].to_string(), "line 3: unknown setting Nope");
    }
}
