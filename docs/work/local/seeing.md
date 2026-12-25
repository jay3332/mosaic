# Seeing: `render`, `tree`, `try`, `run`
Status: working
Updated: 2026-12-25 11:23 UTC
Paths: as on the board: new folder `crates/mosaic_tools/src/stage/`, the crate `crates/mosaic_preview`, commands in `crates/mosaic_cli/src/commands/`, and what stands under *For others*

## Done
- **`mosaic run [what]`** shows a package, a file, an address or a component in a window. It uses the terminal with `--target terminal`, without a display, when the display can't be reached, and for programs that are only for terminals. What is saved shows at once, and state stays. What is wrong lies over the program, with its place, its lines and a button for fixes that are certain, and so does a stop. Code without an end is stopped after 10 seconds, or with Ctrl+C after one.
- **`mosaic tree [what]`** writes what is on the screen as text, with what people will have trouble with. Of what the library makes, it has only what can be read or used, and long lists are shortened.
- **`mosaic render [what]`** makes one picture, or a sheet with a label for each of several sizes, themes, languages, sizes of text, properties and states, in light and dark. Terminals with pictures (Kitty, iTerm2, Sixel) show it at once.
- **`mosaic try [what] '<actions>'`** uses a program and says after each action what changed: states by the part that differs, events, what went out, the screen by view, the focus, new problems. If an action can't be done, it says why, and what there is instead.
- **The stage** (`mosaic_tools::stage`) is under the last three, and for others to build on: a component or an app that runs without a window, the same every time. Nothing reaches the network, files or C, values that nobody gave are made up, and the answer says so. Its module documentation has an example.
- Only as much of the library is checked as a program uses, which makes all of them fast.
- `tools.md` has `--touch`, `--reduced-motion`, `--time` and `--source`, as the board said. The README, the guide and the skill `mosaic` say what the commands do now.

### What it costs
Release builds of 25 Dec, 03:27 to 07:03, not measured again since. Others compiled at the same time (load 19 to 34 on 4 cores), so the time of the processor says more than the clock. The best of many runs, from the start of the process:

| Command | Clock | Processor | Instructions |
|---|---|---|---|
| `tree examples/counter.mos` | 28.5 ms | 28 ms | 121 million |
| `tree examples/mail` | 78 ms | 50 ms | 198 million |
| `tree examples/apps/sheet` | 90 ms | 77 ms | |
| `render examples/invite_row.mos` | 118 ms | 43 ms | 189 million |
| `render examples/mail` | 153 ms | 82 ms | 402 million |
| `render examples/mail`, three sizes, light and dark | 334 ms | 167 ms | 1067 million |
| `run examples/counter.mos`, first picture in Xvfb | 131 ms | 30 ms | |
| `run examples/apps/board`, the same | 359 ms | 120 ms | |

- The goals are 50 ms for `tree` and 100 ms for `render` of a small component. `tree` reaches its goal. `render` reaches it in time of the processor, and nobody has seen it on the clock, because the machine was never quiet.
- For `counter.mos`, half of the instructions are for parsing the library, and for `mail` a third. Most of its text are the drawings of icons, so not to parse these would be the next step.

## To go on
Everything is pushed, and nothing is half done. Two tests are red, see *How it was tested*.

| Command | Where |
|---|---|
| all | `crates/mosaic_tools/src/stage/`: `subject.rs` finds what is meant, `surroundings.rs` has the options, `script.rs` checks and prepares, `tree.rs` and `notes.rs` say what is seen. `crates/mosaic_cli/src/commands/seeing.rs` is `tree` |
| `render` | `stage/render/`, `commands/render.rs`, `mosaic_tui/src/inline.rs` for pictures in terminals |
| `try` | `stage/trying/`, `commands/trying.rs`, `mosaic_interp/src/value/differs.rs` |
| `run` | `crates/mosaic_preview`, whose `README.md` has a table of its files, and `mosaic_tools::run` for files, network, storage and the watchdog |

What comes next, in the order of what helps most:
1. **`mosaic run --target web`.** Chapter 1 of the guide says that it opens a browser, and the command says that it can't yet and names `mosaic build`. It is possible now: `mosaic build` made pages of 18 of the 23 programs that were tried at 10:20 (`examples/*.mos`, `mail` and `apps`). Of the other five, three need an `app`, and two are not made for the web. Missing is a small server in `mosaic_preview` that builds with `mosaic_tools::build` after each change (half a second for a small program) and tells the page to load again. The page needs a way to show mistakes, and state would be lost.
2. **The tools `render`, `tree` and `try` of `mosaic mcp`** can use `Subject::find`, `Surroundings::read`, `Shots::sheet`, `Steps::read` and `Attempt`.
3. Previews and values from the samples of tests, as soon as the language has them. Until then `--props` takes their place.
4. In `run`: more than the first window of an app, C functions, painting with a graphics card, `--json` in terminals. The command says so where it matters.

Tried, and didn't work: `kill -INT` for a command that a script has started in the background does nothing, because shells have such commands ignore the signal, and the command respects that.

## How it was tested
On Linux in a container with 4 cores, which others used at the same time. **Not tested: macOS and Windows.** For these, `mosaic_tui` was only compiled (`cargo check --target`).

**With the shared branch at `dcc1c2a2`**, until `87a406aed`, each crate with `cargo test --no-fail-fast -p <crate>`, 10:51 to 11:23 UTC, load 13 to 22. The red ones were corrected and then run again, not everything from the start. `cargo fmt --check` and `cargo clippy --all-targets --no-deps -- -D warnings` are clean for these four:

| | Passed | Failed | Left out |
|---|---|---|---|
| `mosaic_tools` | 190, and 10 examples in the documentation | 0 | |
| `mosaic_cli`, `program` | 92 | 0 | `build::makes_programs`, which needs minutes |
| `mosaic_cli`, `terminal`, in a pseudo terminal | 30 | **2** | `stage::stage`, which needs a script |
| `mosaic_cli`, the command itself | 5 | 0 | |
| `mosaic_preview` | 15 | 0 | |
| `mosaic_tui` | 32, 114 and 2 | 0 | |

The two that are red don't come from here, as far as the files say. The shared branch itself was not run:
- `everything::every_example_runs`: `album`, `checkout` and `invite_row` export components with types that aren't exported, which the checker refuses since the last merge. `local/join` has the correction, and the one for four chapters of the guide.
- `gallery::choices` expects `◉  Medium`, and the library draws `● Medium`. The test came with "Save unfinished work: the nine engineers at 09:42", and nothing in `std` came with it. Whoever draws the choices has to say which one is right.

`mosaic_check`, `mosaic_interp` and `mosaic_scene` were not run.

**By hand, as three people** (25 Dec, 10:00 to 11:00, development build):
- *Somebody who begins*: README and chapter 1 of the guide in Xvfb and in tmux: `mosaic new`, `run`, clicks, other words, several mistakes, a stop, a loop, an empty and a missing file, and corrections. All four templates with `check`, `test`, `tree`, `render`, `try` and `run`. The pictures were looked at.
- *An agent*: a card and a page written from the skill, then `check`, `tree` in two sizes, `render` as a sheet, `try` with three actions.
- *Somebody with nonsense*: no files, no package, binary files, no rights, a full disk (a small `tmpfs`), pipes that close, a closed standard output, sizes from 0 to 100,000, loops without an end, recursion, a list that grows without an end, 100,000 views, `/dev/zero`, wrong actions, Ctrl+C at ten moments from the start on, `--json` with mistakes. Each had an answer in plain words and the number that `tools.md` gives.

What this found, and what is corrected, with a test for each:
- With `mosaic run` open, a program without `app` in place of the template, as in chapter 1, gave "hello has no `app`". What nobody has named is looked for again after each change.
- A file whose only component has a mistake was told to have "no component to show". Now the mistake is shown.
- Ctrl+C in a terminal did nothing for ten seconds while a program was in a loop.
- `mosaic try --from /dev/zero` read until the memory was full.
- `mosaic check --watch` could call a program right while an editor was writing it.
- The place of a long mistake stood twice in the window.
- After the last merge, `mosaic run` showed no mistakes and no stops over a program any more: its own sheet, `problems.mos`, exported a component with a type that isn't exported, and was left out in silence. The test `what_shows_mistakes_has_none` says so now at once.

Earlier today: sway at a scale of 1.5, Sixel in xterm, dark and light. Kitty and iTerm2 only by the bytes that they get, in tests.

## Questions
1. **Shall `mosaic run --target web` be made here?** See *To go on*. Meanwhile the command says what it can't do, and programs that are only for the web run in a window.
2. **May these go into `tools.md`?** They are built and in the help. For `try`: the actions `focus` and `back`, `--from`, `--go-on`, `--tree`, `--render end` or `each`, `--out`. For `render`: `--after` (for `tree` too), several `--theme`, `--locale`, `--text-scale` and `--props`, `--out` with a folder or `-`, the folder `.mosaic`, pictures in terminals, at most 1568 pixels, columns, and leaving out what is empty. For all: `--size 390` without a height. Meanwhile they stay as they are.

## For others
Changed outside of the paths, each in a commit of its own:
- **`mosaic_tui`**: `Waker::is_interrupted` tells another thread that Ctrl+C was pressed while the program is busy. On Windows it is always false, so a loop there is stopped only after ten seconds. `Screen` takes several scenes, and `inline.rs` writes pictures.
- **`mosaic_paint`**: `png::encode` is new inside. It takes between a fourth and a seventh of the time, with files of the same size within 1 %.
- **`mosaic_tools/src/bind.rs`**: one line, for `clippy`.
- **`mosaic_tools`**: `run/{terminal,sheet,source}.rs` are gone. What they did is in `crates/mosaic_preview/src/{terminal,shown,source}.rs`, for windows and terminals in one way.
- **`README.md`, `docs/guide/README.md`, `skills/mosaic/SKILL.md`**: a few sentences about what works. Chapter 1 of the guide still promises `mosaic run --target web`.
- **`architecture.md`** could have the line: `mosaic_preview` | `mosaic run`: a program in a window or a terminal, which goes on while it is edited | tools, shell, tui |

Found elsewhere:
- **`mosaic_check`**: `stale_lambdas` stops the checker with an index out of bounds (`kept.rs`): functions are made after `effects` has filled `does`. The test `lowered` showed it. It was not looked at again after the last merges.
- **Lazy columns** (`mosaic_scene` or the interpreter): with something before the `for`, everything is made: `Column(lazy: true) { Text("head") for i in 0..<500 key i { … } }` in a `Scroll`. `examples/apps/sheet` pays for all its cells.
- **`mosaic_ir`**: `split_dark` in `opt` needs an `app`. Without one, `dark` changes no colors. The stage gives each program an app for this.
- **`mosaic_interp`**: `Session::resize` gives all windows of an app one size.
- **`mosaic_scene`**, `edit/change.rs`: line breaks in text that is pasted into a field of one line go away, so "milk⏎bread" becomes "milkbread". Chromium puts a space there.
- **`mosaic_package`**: a file without rights gives "this file can't be read: Permission denied (os error 13)". `mosaic_tools::files::describe` has words for that.
- **`mosaic new`** on a full disk leaves a folder that is half made.
- **Three examples have no `app`** and need values: `checkout`, `invite_row`, `kernels`. `run` shows the first two with values that are made up; `checkout` also needs `--with payments=Bank`, which the message says.
