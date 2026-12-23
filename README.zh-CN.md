# svhs

**播放 VHS 的 `.tape` 脚本，输出动画 SVG。** 任意缩放都清晰，一个文件同时适配浅色和深色，单个可执行文件，不用装任何别的东西。

[English](README.md)

![svhs 播放脚本、生成 SVG 并检查](examples/demo.svg)

上面这张图就是 SVG。放大看看，或者切换一下系统的深浅色模式。

## 为什么做这个

README 里的终端演示大多是 GIF：高分屏上发虚，只有一种配色，而且程序改了以后，图往往就悄悄过期了。

[VHS](https://github.com/charmbracelet/vhs) 的思路很好：把演示写成脚本。svhs 读同样的脚本，但输出 SVG：

- **清晰。** 文字就是文字，字体内嵌，在哪里看都一样。
- **深浅色。** 一个文件自动跟随读者的配色。
- **可检查。** `svhs check` 会重新播放脚本，输出变了就报错。放进 CI，README 里的演示就成了测试。
- **小。** 数据见下文。
- **独立。** 5 MB 的单个文件，不需要 ffmpeg、浏览器或额外字体。

<img src="docs/gif-vs-svg.png" width="838" alt="同一张表格：GIF 发虚，SVG 清晰">

同一个脚本，左边由 VHS 播放，右边由 svhs 播放。这是高分屏上 README 里的实际效果，再放大一倍。字体不同，是因为 VHS 用系统里装的字体，svhs 自带字体。

## 安装

```sh
curl -fsSL https://raw.githubusercontent.com/junjunup/svhs/main/install.sh | sh
```

也可以用 `cargo install --git https://github.com/junjunup/svhs`，或者从 [Releases](https://github.com/junjunup/svhs/releases) 下载 macOS、Linux、Windows 版本。

## 使用

```sh
svhs new demo.tape    # 生成一个脚本模板
svhs demo.tape        # 输出 demo.svg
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

然后在 README 里写 `![demo](demo.svg)`。

已有的 tape 可以直接用，`Output demo.gif` 会输出成 `demo.svg`。VHS 仓库里的 109 个示例脚本，除了故意写错的那个，svhs 都能读。

用 asciinema 录的也行：`svhs session.cast`，支持 asciicast v2 和 v3。

### 写在注释里的选项

VHS 没有的功能写在注释里，这样同一个脚本两边都能用：

```elixir
# svhs: light-theme "Catppuccin Latte"
# svhs: font ./MyNerdFont.ttf
# svhs: ignore \d+(\.\d+)?m?s
```

`light-theme` 是读者使用浅色模式时的主题；`font` 用来嵌入 JetBrains Mono 没有的字符，比如图标；`ignore` 用来忽略每次都不同的输出，比如耗时。`svhs themes` 列出全部 348 个主题。

### 让演示不过期

```yaml
- uses: junjunup/svhs@v0.1.0
  with:
    check: docs/*.tape
```

比较的是每次停顿结束时的画面，和输出快慢无关。所以记得用 `Wait` 等命令跑完再往下走，这样 CI 机器再慢，看到的也和你一样。

这个页面上的两个动画也是[这样检查](.github/workflows/ci.yml)的。

## 不只是文字

![颜色、表格、样式、宽字符和制表符](examples/showcase.svg)

制表符和色块是按图形画的，所以表格和进度条没有缝隙。

## 体积

同样的脚本，分别用 VHS 2.0.1 和 svhs 播放：

| | GIF | SVG | SVG 实际传输 |
|---|--:|--:|--:|
| [vim 里滚动](bench/vim.tape) | 575 KB | 60 KB | 12 KB |
| [100 行彩色日志](bench/log.tape) | 1154 KB | 162 KB | 16 KB |
| [每秒 20 次整屏重绘](bench/redraw.tape) | 1425 KB | 1115 KB | 108 KB |

网页服务器会压缩 SVG，所以有最后一列。最后一行是对 svhs 最不利的情况，这种特效更适合做成视频。[`bench/run.sh`](bench/run.sh) 可以复现。

## 什么时候该用别的

- 需要 GIF、MP4、WebM，比如发社交平台：用 [VHS](https://github.com/charmbracelet/vhs)。
- 希望读者能暂停、复制文字：用 [asciinema](https://asciinema.org)。
- 终端里要显示图片（Sixel、Kitty 协议）：svhs 不支持。

## 反馈

和 VHS 播放结果不一致就算 bug，欢迎带上脚本[提 issue](https://github.com/junjunup/svhs/issues)。

代码和文档由 [Claude Code](https://claude.com/claude-code) 编写。

MIT 许可。字体和主题的来源见 [THIRD_PARTY.md](THIRD_PARTY.md)。本项目与 Charm 无关，感谢他们设计了 tape 语言。
