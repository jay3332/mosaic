# `mosaic run` in a window on macOS and Windows

Status: ready
Updated: 2026-12-25 18:11 UTC
Paths: `crates/mosaic_preview`, `.github/workflows/shell.yml`, this report

On [the third machine](machine-3.md). From `next-3`, part 3. The machine has Linux without a display, so the other two systems are tried on GitHub's machines.

## Done

**`mosaic run` does the same on Linux, macOS and Windows**, in a window and in a terminal, and `tree`, `render` and `try` give the same there: the texts are equal, and the pictures don't differ in a single bit.

**The test** is `crates/mosaic_preview/tests/everywhere`. It does what a person does, with the mouse and the keys of the system, and sees what a screen reader is told (AT-SPI, the accessibility of macOS, UI Automation), so it needs nothing in the command that is only there for tests. In a window and in a terminal:

1. opens `examples/counter.mos` and waits for the buttons,
2. clicks *More*, presses the space bar, and clicks *Less*,
3. saves the file with another text, and waits until it shows with the same number in it,
4. saves it with a mistake, and waits for the card with the place and the wrong name,
5. corrects it, and sees the program go on with its number,
6. clicks once more, closes the window (Alt+F4, Command+W; in a terminal Ctrl+C), and waits for the end of the command.

After that come `tree`, `render` in light and dark, and `try` with three steps and a picture. The job *mosaic run on …* of the workflow *Windows and input* does all this on the three systems, and *The same on all three* compares what they gave. It can be started alone, in about 12 minutes:

```sh
gh workflow run shell.yml --ref <branch> -f part='mosaic run'
```

**Three mistakes that it found**, all corrected:

- **The window of `mosaic run` said nothing to screen readers.** Built programs did, but nobody who works with one could use the preview, nor any tool that sees windows as a screen reader does. Now it tells what lies on top: the program, or the card about what is wrong with it. This is `src/access.rs`.
- **Command+W closed no window of any Mosaic program on a Mac.** The menu *Window* had no *Close*. It has it now, and the program decides about it, as with the red button (`crates/mosaic_shell/src/apple/macos/menu.rs`, two lines).
- The first change after a screen reader had asked sent the whole tree once more.

## How it was tested

- On GitHub, the run [51810429716](https://github.com/jay3332/mosaic/actions/runs/51810429716) with `f25b10c15`: `ubuntu-latest`, `macos-latest` and `windows-latest` are green, and so is the comparison. I looked at the pictures of the windows: the same but for their title bars.

| Seconds until it is seen, in a window | Linux | macOS | Windows |
| --- | --- | --- | --- |
| The window, from the start of the command | 0.2 | 0.9 | 0.8 |
| A change that was saved | 0.07 | 0.8 | 0.1 |
| A mistake | 0.2 | 0.9 | 0.1 |
| The command ends after the window | under 0.1 | 0.2 | under 0.1 |

  Linux is this machine (4 cores), the others are GitHub's. The build is the one of `cargo build`, not a release. Each number has the time in it that it takes to ask for all views, which is up to 0.4 s on GitHub's Macs. They are for finding out whether something hangs, not for comparing systems.
- `cargo test -p mosaic_preview` with the shared branch of 17:57: 29 pass, and the one that needs a display is left out. New is `screen_readers_hear_of_what_lies_on_top`: a press that comes from a screen reader, what is told after it, a mistake over the program, and the program again.
- `cargo clippy -p mosaic_preview --all-targets --no-deps -- -D warnings` and `cargo fmt`: nothing. `cargo check -p mosaic_shell --target aarch64-apple-darwin`: nothing.
- **Size of the command**, a release for Linux: 41.92 MB before, 42.25 MB now, which is 0.8 % more. It is AccessKit's tree of the scene, and what speaks AT-SPI. Programs that `mosaic build` makes don't change.

## Questions

1. **Command+W belongs to the menu now**, as Command+M, H and Q did before, so a program on a Mac doesn't hear of it. A program with tabs wants to close a tab with it. No example or component uses that key. Proposal: leave it so until shortcuts are written once (`additions.md`, 15), and then let the menu bar take only what the program hasn't.

## For others

- `crates/mosaic_shell`: *Close* in the menu of macOS, in a commit of its own.
- `local/seeing-2` shows several windows and rewrites `preview.rs`, `shown.rs` and `window.rs` in `crates/mosaic_preview`. Here these files changed only a little: `scene()` gives `&mut Scene`, `Shown` has `is_another`, and `window.rs` has the field `told`, a call after `paint`, and `fn accessibility`. With several windows each one needs its own `Told` and its own `is_another`. Whoever is joined second does that; I can, if it is this branch.
- The workflow runs for changes in `crates/mosaic_shell` and in this test, not for every change in `crates/mosaic_preview`, because the other jobs of it take a quarter of an hour on three systems. Start it by hand after larger changes there.

## To go on

- Nothing is open but the question, and several windows once `seeing-2` is joined.
- To try it here without a display: `python3 -m venv --system-site-packages venv`, `venv/bin/pip install -r crates/mosaic_preview/tests/everywhere/requirements.txt`, then `venv/bin/python crates/mosaic_preview/tests/everywhere/everywhere.py target/debug/mosaic pictures`. The packages of the system are in the workflow.
