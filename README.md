# svhs

**Play a VHS `.tape`, get an animated SVG.** Sharp at any size, light and dark in one file, and one
binary with nothing to install next to it.

[简体中文](README.zh-CN.md)

![svhs plays a tape, writes an SVG and checks it](examples/demo.svg)

That picture is an SVG. Zoom in, or switch your system between light and dark.

## Why

Terminal demos in READMEs are mostly GIFs. They blur on every high-density screen, come in one
color scheme, and quietly go out of date.

[VHS](https://github.com/charmbracelet/vhs) has the right idea: write the demo as a script. svhs
reads the same scripts and writes SVG instead of video:

- **Sharp.** Text stays text, in an embedded font, so it looks the same everywhere.
- **Light and dark.** One file follows the reader's color scheme.
- **Checked.** `svhs check` plays the tape again and fails if the output changed. Run it in CI and
  the demo in your README is a test.
- **Small.** See the numbers below.
- **Self-contained.** A 5 MB binary. No ffmpeg, no browser, no fonts to install.

<img src="docs/gif-vs-svg.png" width="838" alt="The same table twice: blurred as a GIF, sharp as an SVG">

The same tape, played by VHS and by svhs, as a high-density screen shows it in a README, enlarged
twice. The fonts differ because VHS uses the ones you have installed and svhs brings its own.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/junjunup/svhs/main/install.sh | sh
```

Or `cargo install --git https://github.com/junjunup/svhs`, or take a binary for macOS, Linux or
Windows from the [releases](https://github.com/junjunup/svhs/releases).

## Use

```sh
svhs new demo.tape    # a tape to start from
svhs demo.tape        # writes demo.svg
```

```elixir
# demo.tape
Output demo.svg
Set Theme "Catppuccin Mocha"

Type "echo Hello"
Enter
Wait
Sleep 2s
```

Then put `![demo](demo.svg)` in your README.

Already have tapes? They work as they are. `Output demo.gif` becomes `demo.svg`. Of the 109 example
tapes in the VHS repository svhs reads all but the one that is broken on purpose.

Recorded with asciinema? `svhs session.cast` converts asciicast v2 and v3.

### Options in comments

What VHS has no command for goes into comments, so your tapes keep working in both tools:

```elixir
# svhs: light-theme "Catppuccin Latte"
# svhs: font ./MyNerdFont.ttf
# svhs: ignore \d+(\.\d+)?m?s
```

`light-theme` is used when the reader prefers a light color scheme. `font` embeds the characters
JetBrains Mono lacks, such as icons. `ignore` is for output that differs between runs, like times.
`svhs themes` lists all 348 themes.

### Keep demos up to date

```yaml
- uses: junjunup/svhs@v0.1.0
  with:
    check: docs/*.tape
```

```console
$ svhs check docs/demo.tape
stale docs/demo.svg
--- in the SVG
+++ now
@@ -1,3 +1,3 @@
 > mytool --version
-mytool 1.4.0
+mytool 1.5.0
```

What counts are the screens at the end of each pause, not how fast they appeared. So `Wait` for a
command to finish before the tape goes on, and a slow CI machine will see the same thing you did.

Both animations on this page are checked [this way](.github/workflows/ci.yml).

## More than text

![Colors, a table, styles, wide characters and box drawing](examples/showcase.svg)

Box drawing and block characters are drawn as shapes, so tables and bars have no gaps in them.

## Size

The same tapes, played by VHS 2.0.1 and svhs:

| | GIF | SVG | SVG over the network |
|---|--:|--:|--:|
| [Scrolling in vim](bench/vim.tape) | 575 KB | 60 KB | 12 KB |
| [100 lines of colored log](bench/log.tape) | 1154 KB | 162 KB | 16 KB |
| [Every cell redrawn, 20 times a second](bench/redraw.tape) | 1425 KB | 1115 KB | 108 KB |

Web servers compress SVG, hence the last column. The last row is the worst case for svhs: for
plasma effects, make a video. [`bench/run.sh`](bench/run.sh) repeats the measurement.

## When to use something else

- You need GIF, MP4 or WebM, say for social media: [VHS](https://github.com/charmbracelet/vhs).
- You want readers to pause and copy text: [asciinema](https://asciinema.org).
- You show images inside the terminal (Sixel, Kitty): svhs does not draw those.
- The demo goes into email or chat, where SVG often does not show.

## How it works

svhs runs your shell in a pseudo terminal, feeds its output to
[avt](https://github.com/asciinema/avt), the terminal emulator of asciinema, and notes which rows
change when. In the SVG each row is a strip of all its states, and a stepped CSS animation shifts
the right one into view. Rows that stay the same cost nothing. Typing would still store a line once
per key press, so a typed line is stored once, behind a curtain that moves with the cursor. There is
no JavaScript, which is why it runs inside an `<img>` on GitHub.

## Contributing

Tapes that play differently than in VHS are bugs; please
[open an issue](https://github.com/junjunup/svhs/issues) with the tape. `cargo test` runs
everything, `svhs examples/demo.tape` redraws the picture at the top.

The code and these pages were written with [Claude Code](https://claude.com/claude-code).

MIT licensed. Fonts and themes: [THIRD_PARTY.md](THIRD_PARTY.md). Not affiliated with Charm; thank
you for the tape language.
