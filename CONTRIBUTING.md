# Contributing to RustCMD

Issues and pull requests are welcome in English or Indonesian. For anything larger than a small fix, open an issue first so we can agree on the approach.

## Setup

You need Windows 10 or 11 and a current stable Rust with the MSVC toolchain.

```powershell
cargo run     # debug build, no administrator rights
cargo test    # run this from PowerShell or CMD
```

Don't run the tests from Git Bash. Some of them call `sort`, and Git Bash finds the Unix version instead of the one in Windows.

Set `RUSTCMD_DATA` to a scratch folder to keep your own settings and themes untouched while developing.

## Where things are

| File in `src/` | Responsibility |
| --- | --- |
| `parser.rs` | Quotes, `^`, pipes, redirects, `&&`, `%VAR%` |
| `shell.rs` | Session state and running a parsed line |
| `builtins.rs` | `dir`, `copy`, `set`, and the other built-in commands |
| `program.rs`, `pty.rs` | Finding and starting other programs, ConPTY |
| `term.rs`, `decode.rs` | Screen contents, ANSI codes, text decoding |
| `agent.rs`, `panes.rs` | Detecting AI agents and splitting the screen |
| `app.rs`, `bars.rs`, `view.rs` | Window, tabs, drawing, keyboard, mouse |
| `theme.rs` | Built-in themes, custom themes, settings |
| `win.rs` | Thin wrappers around Windows APIs |

## Good first changes

- Recognize another AI agent: add its program name to `AGENTS` in `agent.rs`, plus a test.
- Add a built-in theme in `theme.rs`.

## Pull requests

- Keep each pull request to one change, and add a test when behavior changes.
- Comments, test names, and interface text are in Indonesian. If you don't write Indonesian, use English and say so in the pull request; it can be translated during review.
- Don't reformat files you aren't changing. The code does not follow default `rustfmt` output, so running `cargo fmt` creates a very large diff.
- Commit messages follow `type: description`, for example `fix: keep the selection after scrolling`.
