mod boxdraw;
mod cast;
mod check;
mod config;
mod font;
mod keys;
mod record;
mod screen;
mod svg;
mod tape;
mod theme;
mod vt;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use config::Config;
use font::Fonts;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tape::{Command, Line};

/// Turn .tape files into small, sharp, animated SVGs.
#[derive(Parser)]
#[command(version, args_conflicts_with_subcommands = true, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Sub>,
    #[command(flatten)]
    render: Render,
}

#[derive(Args)]
struct Render {
    /// A .tape file to play, or an asciinema .cast file to convert
    file: Option<PathBuf>,
    /// Where to write, instead of the paths in the tape [.svg, .cast, .txt]
    #[arg(short, long)]
    output: Vec<PathBuf>,
    /// Theme to use, instead of the one in the tape
    #[arg(long)]
    theme: Option<String>,
    /// Second theme for viewers who prefer a light color scheme
    #[arg(long)]
    light_theme: Option<String>,
    /// Font file to embed for characters JetBrains Mono lacks, such as icons
    #[arg(long)]
    font: Vec<PathBuf>,
    /// Print nothing but errors
    #[arg(short, long)]
    quiet: bool,
}

#[derive(Subcommand)]
enum Sub {
    /// Play tapes again and fail if their SVGs are out of date
    Check {
        #[arg(required = true)]
        tapes: Vec<PathBuf>,
        /// Pattern for output that may differ, such as '\d+ms'
        #[arg(long)]
        ignore: Vec<String>,
    },
    /// Look for mistakes in tapes without playing them
    Validate {
        #[arg(required = true)]
        tapes: Vec<PathBuf>,
    },
    /// Write a tape to start from
    New { file: PathBuf },
    /// List the themes
    Themes,
}

const TEMPLATE: &str = r##"# Play this with: svhs demo.tape
Output demo.svg

Set FontSize 22
Set Width 1000
Set Height 420
Set Padding 24
Set WindowBar Colorful
Set BorderRadius 10
Set Theme "Catppuccin Mocha"

# A comment for VHS, an option for svhs: colors for light mode.
# svhs: light-theme "Catppuccin Latte"

Type "echo 'Hello from svhs'"
Sleep 300ms
Enter
Wait
Sleep 3s
"##;

/// Colors a word for people, but not for pipes or anyone who set NO_COLOR.
fn paint(tty: bool, code: &str, word: &str) -> String {
    if tty && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty()) {
        return format!("\x1b[{code}m{word}\x1b[0m");
    }
    word.to_string()
}

fn note(word: &str) -> String {
    paint(std::io::stderr().is_terminal(), if word == "error" { "1;31" } else { "32" }, word)
}

fn is_cast(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "cast")
}

fn load(path: &Path) -> Result<Vec<Line>> {
    let src = std::fs::read_to_string(path).with_context(|| format!("could not read {}", path.display()))?;
    tape::parse(&src, Path::new(".")).map_err(|errors| {
        let list: Vec<String> = errors.iter().map(|e| format!("  {e}")).collect();
        anyhow::anyhow!("{} has mistakes:\n{}", path.display(), list.join("\n"))
    })
}

/// Where the tape wants its output. Video files become SVGs of the same name.
fn outputs(tape: &[Line], notes: &mut Vec<String>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for l in tape {
        let Command::Output(p) = &l.command else { continue };
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        let target = match ext {
            "svg" | "cast" | "txt" | "ascii" | "test" => p.clone(),
            "gif" | "mp4" | "webm" => {
                let svg = p.with_extension("svg");
                notes.push(format!("{} is written as {}", p.display(), svg.display()));
                svg
            }
            _ => {
                notes.push(format!("skipped {}: only .svg, .cast and .txt can be written", p.display()));
                continue;
            }
        };
        if !out.contains(&target) {
            out.push(target);
        }
    }
    out
}

fn save(path: &Path, data: &str) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, data).with_context(|| format!("could not write {}", path.display()))
}

fn render(r: Render) -> Result<()> {
    let file = r.file.context("no file given")?;
    let say = |s: String| {
        if !r.quiet {
            eprintln!("{s}");
        }
    };
    let mut notes = Vec::new();
    let mut targets = r.output.clone();
    let label = file.file_stem().and_then(|s| s.to_str()).unwrap_or("terminal").to_string();

    let source = if is_cast(&file) { Vec::new() } else { load(&file)? };
    let mut cfg = Config::from_tape(&source)?;
    if let Some(t) = &r.theme {
        cfg.theme = theme::find(t)?;
    }
    if let Some(t) = &r.light_theme {
        cfg.light_theme = Some(theme::find(t)?);
    }
    cfg.fonts.extend(r.font.iter().cloned());
    let fonts = Fonts::load(&cfg.fonts)?;
    if let Some(f) = &cfg.font_family
        && !f.to_lowercase().contains("jetbrains")
        && cfg.fonts.is_empty()
    {
        notes.push(format!("FontFamily {f} is ignored: the SVG embeds JetBrains Mono"));
    }

    let rec = if is_cast(&file) {
        cfg.padding = 24.0;
        let src =
            std::fs::read_to_string(&file).with_context(|| format!("could not read {}", file.display()))?;
        cast::read(&src, &mut cfg).with_context(|| format!("could not convert {}", file.display()))?
    } else {
        if targets.is_empty() {
            targets = outputs(&source, &mut notes);
        }
        notes.append(&mut cfg.warnings);
        say(format!("{} {}", note("playing"), file.display()));
        record::record(&source, &cfg)?
    };
    if targets.is_empty() {
        targets.push(file.with_extension("svg"));
    }
    let grid = cfg.grid();
    notes.iter().for_each(|n| say(format!("note: {n}")));

    let transcript = (!rec.transcript.is_empty()).then(|| check::pack(&rec.transcript));
    for path in &targets {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let data = match ext {
            "svg" => svg::render(&svg::Film::new(&rec, &label, transcript.clone()), &cfg, grid, &fonts)?,
            "cast" if is_cast(&file) => bail!("{} is an asciicast already", file.display()),
            "cast" => cast::write(&rec),
            "txt" | "ascii" | "test" => rec.transcript.iter().map(|s| s.join("\n") + "\n────\n").collect(),
            _ => bail!("cannot write {}: use .svg, .cast or .txt", path.display()),
        };
        save(path, &data)?;
        let kb = data.len() as f64 / 1024.0;
        let secs = (rec.end - rec.frames[0].at) as f64 / rec.fps as f64 / cfg.playback_speed;
        say(format!(
            "{} {} ({kb:.1} KB, {secs:.1}s, {} frames)",
            note("wrote"),
            path.display(),
            rec.frames.len()
        ));
    }
    for (path, frame) in &rec.screenshots {
        let path = path.with_extension("svg");
        let film = svg::Film {
            frames: std::slice::from_ref(frame),
            rows: &rec.rows,
            end: 1,
            fps: rec.fps,
            label: &label,
            transcript: None,
        };
        save(&path, &svg::render(&film, &cfg, grid, &fonts)?)?;
        say(format!("{} {}", note("wrote"), path.display()));
    }
    Ok(())
}

/// Whether the SVGs of a tape are up to date.
fn check_one(path: &Path, ignore: &[String]) -> Result<bool> {
    let source = load(path)?;
    let cfg = Config::from_tape(&source)?;
    let mut svgs = outputs(&source, &mut Vec::new());
    svgs.retain(|p| p.extension().is_some_and(|e| e == "svg"));
    if svgs.is_empty() {
        svgs.push(path.with_extension("svg"));
    }
    let rec = record::record(&source, &cfg)?;
    let ignore: Vec<String> = cfg.ignore.iter().chain(ignore).cloned().collect();
    let mut fresh = true;
    let tty = std::io::stdout().is_terminal();
    for svg in svgs {
        let old = match std::fs::read_to_string(&svg) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fresh = false;
                println!("{} {}", paint(tty, "1;31", "missing"), svg.display());
                continue;
            }
            read => read.with_context(|| format!("could not read {}", svg.display()))?,
        };
        match check::compare(&old, &rec.transcript, &ignore).with_context(|| format!("{}", svg.display()))? {
            None => println!("{}    {}", paint(tty, "32", "ok"), svg.display()),
            Some(diff) => {
                fresh = false;
                println!("{} {}", paint(tty, "1;31", "stale"), svg.display());
                for line in diff.lines() {
                    let code = match line.as_bytes().first() {
                        Some(b'-') => "31",
                        Some(b'+') => "32",
                        _ => "2",
                    };
                    println!("{}", paint(tty, code, line));
                }
            }
        }
    }
    Ok(fresh)
}

fn run() -> Result<bool> {
    let cli = Cli::parse();
    match cli.command {
        None => render(cli.render)?,
        Some(Sub::Themes) => theme::names().iter().for_each(|n| println!("{n}")),
        Some(Sub::New { file }) => {
            if file.exists() {
                bail!("{} already exists", file.display());
            }
            save(&file, &TEMPLATE.replace("demo.svg", &file.with_extension("svg").to_string_lossy()))?;
            eprintln!("wrote {}; play it with: svhs {0}", file.display());
        }
        Some(Sub::Validate { tapes }) => {
            let mut valid = true;
            for t in &tapes {
                if let Err(e) = load(t).and_then(|s| Config::from_tape(&s)) {
                    valid = false;
                    println!("{e:#}");
                }
            }
            return Ok(valid);
        }
        Some(Sub::Check { tapes, ignore }) => {
            let mut fresh = true;
            for t in &tapes {
                fresh &= check_one(t, &ignore)?;
            }
            if !fresh {
                eprintln!("run svhs on these tapes to update them");
            }
            return Ok(fresh);
        }
    }
    Ok(true)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{}: {e:#}", note("error"));
            ExitCode::from(2)
        }
    }
}
