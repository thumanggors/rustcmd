# RustCMD

[![CI](https://github.com/thumanggors/rustcmd/actions/workflows/ci.yml/badge.svg)](https://github.com/thumanggors/rustcmd/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/thumanggors/rustcmd)](https://github.com/thumanggors/rustcmd/releases/latest)
[![License: MIT](https://img.shields.io/github/license/thumanggors/rustcmd)](LICENSE)

A Windows terminal with its own CMD-style shell, written in Rust. Start an AI coding agent such as Claude Code, Codex, or Aider, and it opens a second terminal next to it.

[Bahasa Indonesia](README.id.md) · [Download](https://github.com/thumanggors/rustcmd/releases/latest) · [Report a bug](https://github.com/thumanggors/rustcmd/issues/new/choose)

![RustCMD with the Cyberpunk theme, running dir, a pipe into findstr, and set /a](docs/assets/shell.png)

> The app's interface, messages, and built-in help are in Indonesian. Command names and switches are the ones you know from CMD.

## What it does

- **Speaks CMD without being CMD.** `dir`, `copy`, `del`, `set` and the other built-ins are implemented in Rust. Pipes, redirects, `&&`, `||`, `&`, and `%VAR%` work as expected. Variables are expanded after parsing, so a value can never inject a `|` or `&`.
- **Splits the screen for AI agents.** Run `claude`, `codex`, `gemini`, `aider`, `opencode`, or another known agent, and a second terminal opens in the same folder. It closes again when the agent exits, unless you used it.
- **Pastes images as file paths.** Press `Ctrl+V` on a screenshot. RustCMD saves it as a PNG and types the path, ready for an agent to read. Files copied in Explorer and files dropped on the window work too.
- **Runs interactive programs.** Python, `git log`, and vim run through the Windows pseudo console (ConPTY).
- **Shows the git branch** in the prompt, read directly from `.git/HEAD`.
- **Has six themes, plus yours.** Matrix, Amber CRT, Cyberpunk, Dracula, Nord, and CMD Klasik. Custom themes are small TOML files. Scanline and glow effects can be turned off.

| Split view for agents | Settings |
| --- | --- |
| ![Agent on the left, second terminal on the right](docs/assets/ai-split.png) | ![Theme, font, and effect settings](docs/assets/settings.png) |

<sub>The split view screenshot uses a stand-in script named <code>claude</code>, not a real agent session.</sub>

## Install

Requires 64-bit Windows 10 (1809 or later) or Windows 11.

1. Download `RustCMD-Setup.exe` from the [latest release](https://github.com/thumanggors/rustcmd/releases/latest).
2. Run it. The installer is not code-signed, so SmartScreen may show a warning. A `.sha256` file is published next to it if you want to verify the download.
3. Open RustCMD from the Start menu, from `Win+R` with `rustcmd`, or by right-clicking a folder and choosing **Buka RustCMD di sini** ("Open RustCMD here"). On Windows 11 that entry is under **Show more options**.

> [!WARNING]
> Release builds always run as administrator, and so does everything you start inside them, including AI agents. If you don't want that, use a debug build: `cargo run` starts without elevation.

## Use

```bat
dir /b | findstr toml && echo found
type notes.txt > copy.txt
set /a X=2*(3+4)
theme dracula
help copy
```

Options, from `Win+R` or a shortcut:

- `rustcmd /d "D:\projects"` starts in that folder.
- `rustcmd /k "git status"` runs a command and keeps the window open.

### Keyboard shortcuts

| Keys | Action |
| --- | --- |
| `Ctrl+T` / `Ctrl+W` | Open / close a tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+Shift+D` | Split the screen, or close the second side |
| `Ctrl+Shift+←` / `Ctrl+Shift+→` | Move between sides |
| `Tab` | Complete a file or folder name |
| `Ctrl+C` | Copy the selection, or stop the program. Press twice quickly to force it |
| `Ctrl+V` | Paste text, an image, or files |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `Ctrl+,` | Settings |

### Built-in commands

`cd` `cls` `copy` `date` `del` `dir` `echo` `exit` `help` `md` `move` `path` `rd` `rem` `ren` `set` `theme` `time` `title` `type` `ver`

Run `help <command>` for the switches. Anything else is looked up in the current folder and on `PATH`.

### Custom themes

Open **Pengaturan** (Settings), then **Buka folder tema** (Open theme folder). Copy the example file, change it, and choose **Muat ulang tema** (Reload themes). Colors you leave out come from the `dasar` (base) theme.

```toml
nama = "My Theme"
dasar = "Nord"

[warna]
latar = "#071A2B"   # background
teks  = "#CFE8F5"   # text
aksen = "#4FD1C5"   # accent
```

## Known limits

- Batch control flow is not available at the prompt: there is no `if`, `for`, `call`, `start`, or `pushd`. `.bat` and `.cmd` files still work, because they are handed to Windows' own `cmd.exe`.
- Windows only.
- The interface is Indonesian only.

## Build from source

You need a current stable [Rust](https://rustup.rs) with the MSVC toolchain. The installer also needs [Inno Setup 6](https://jrsoftware.org/isinfo.php).

```powershell
git clone https://github.com/thumanggors/rustcmd
cd rustcmd
cargo run          # debug build, no administrator rights
cargo test
.\rakit.ps1        # test, build, and create dist\RustCMD-Setup.exe
```

The window is drawn with [egui/eframe](https://github.com/emilk/egui), and ANSI output is parsed with [vte](https://github.com/alacritty/vte).

## Contributing

Bug reports and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the setup, a map of the source, and ideas for a first change. Report security problems [privately](SECURITY.md).

## License

[MIT](LICENSE). The bundled JetBrains Mono fonts are under the [SIL Open Font License](fonts/OFL.txt).
