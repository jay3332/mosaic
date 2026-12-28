# Seeing, second part
Status: ready
Updated: 2026-12-25 19:07 UTC
Paths: `docs/design/tools.md` (options), `crates/mosaic_preview`, `crates/mosaic_tools/src/{stage,run}`, for icons `crates/mosaic_check/{build.rs,src/{icons,project,used}.rs}`, and for windows what stands under *For others*

**The last state, with the shared branch of 18:49 (`0b6718bac`) in it, was tested at 19:07 UTC on Linux**, and nothing failed. Where a table below says "not run" about one of these, this is newer:

| Command | Result |
|---|---|
| `cargo test -p mosaic_preview` | 35 pass, `how_long_answers_take` is ignored |
| `cargo test -p mosaic_tools --lib` | 237 pass, with all of `stage::tested` |
| `cargo test -p mosaic_cli --test program seeing` | 8 pass |
| `cargo test -p mosaic_mcp --test server seeing` | 6 pass |
| `cargo clippy --all-targets --no-deps -- -D warnings` for `mosaic_preview`, `mosaic_tools`, `mosaic_cli`, `mosaic_mcp` and `mosaic_interp` | clean |

**Run 51833539804 on GitHub** tests `mosaic_shell` and `mosaic run` on Linux, Windows, macOS, Android and iOS with this code. It was still running when this was written, and it is the first time that the size of new windows is compiled for Windows and macOS. If it is red there, look at `Window::place` first, see *To go on*.

Not run on the last state: `mosaic_interp` (270 passed at 18:46, before the shared branch came in), `mosaic_cli` as a whole, and `cargo check` of `mosaic_play`, `mosaic_lsp` and `mosaic_c`.

## Done
- `tools.md` has every option of `tree`, `render` and `try` as they are built. Each example in it was tried with the command.
- **Icons that a program can't mean aren't parsed** by `check`, `fix`, `test`, `tree`, `render`, `try` and `run`, nor by the same tools for agents. `crates/mosaic_check/src/icons.rs` says how: an icon stays if its name stands anywhere in the program or in the rest of the library, and a comment takes the place of the others, so every place stays as it is. If a message needs the names of all icons, as a suggestion for a wrong one does, the check starts again with all of them.
- `Project::parsed` still gives whole files. So editors, `mosaic icons`, `mosaic docs` and `mosaic build` have all icons as before, and nothing changed in `mosaic_tools`, `mosaic_lsp`, `mosaic_mcp` and `mosaic_play`.
- The plan had a table of places in the build script. Now that only lists the 156 icons whose names the library has itself, and the places are found line by line, which takes 3 million instructions.
- **`mosaic run` shows all windows of an app**, as chapter 20 says: each with its title, sizes, focus and state, all with the same services. Closing the first one ends the program, and the others go on without one that is closed. See *Several windows*.

### Several windows
- **A change that is saved** shows in all windows. They keep their place, size, state and focus, by the name of the `window`. The first stays open under another name, and only its state begins anew then, as before. A new one opens, one that is gone from the source closes, and another `title`, `width` or `min_width` counts at once. A title from `window.set_title` stays until the source has another `title`. Before, each change took it away.
- **What somebody has closed stays closed** until the program begins anew. Otherwise it would come back with each change that is saved.
- **What is wrong lies over all windows, and goes away in all of them** when it is put away in one. A mistake is about the program: every window then shows the last version that worked, and after a stop none goes on. Over one window alone, the others would look right though they are old or dead, and nobody who writes in an editor sees which one is in front.
- **In a terminal there is only the first window**, because the spec says so and the built program does the same. Nothing of the others runs. `mosaic run` says that once, and how to see another one: `mosaic run <file>:<Component>`. Keys for going from one window to the next would show something that the program never has there.
- `--size` is for the first window. The others have what the program says.
- **Tools see and use all windows** of a program that runs, and `mosaic run --hidden` has them too. `mosaic tree 1` shows each, `mosaic try 1` goes to the one that has the view, and `resize` is for that one. `local/live` had left that out for this part.

### How the windows were tested
**In the crate's own form**: `cargo test -p mosaic_preview` has five new tests in `src/shown/tests/windows.rs`. A person clicks, types and closes in two windows while the program is changed, gets mistakes and stops, and a tool does the same from outside. After every step, what was painted in each window is compared with a picture of everything. New tests in `mosaic_interp` are in `tests/windows.rs` and `tests/sessions.rs`, and one of the command in a terminal is in `mosaic_cli/tests/terminal/running.rs`.

**For real**, in Xvfb with openbox, with screenshots that were looked at, before the tools of `local/live` were in it:
- Titles, sizes and minimum sizes. Typing and clicks in one window change the other, through a service.
- A saved change shows in both, with state, focus and typed text. Another declared size counts, a new window opens, and goes with its line.
- A mistake at the start, a mistake later, and a stop lie over both, and go away in both. *Start again* works in the small window.
- Closing the second by its own button and by its title bar leaves the first, also after a change. Closing the first ends the program with exit code 0, and so does Ctrl+C.
- In a pseudo terminal: the first window with the note, and `src/main.mos:Quick` for the other one.

The same with tools, with `docs/work/local/seeing-2/windows.sh <mosaic> <folder>` and the build of 18:53: `tree` shows both windows; `try` types and clicks in the second, gives it another size and closes it, and the first one shows what has come of it. A saved change comes in between, and both keep their state.

**How to test it again**: that script, and the commands in the table. Nobody has tried Wayland, macOS, Windows or a real screen with two windows, nor `run --hidden` or `run --target web` with them.

| Command | Result | Tried at |
|---|---|---|
| `cargo test -p mosaic_interp` | 270 pass, 1 is ignored | `4df639f84`, 18:46, and `tool_runs` again at `d60bac620` after a correction in it |
| `cargo test -p mosaic_interp --features check --test pages --test themes --test blocks --test words` | **not run**, though `runtime/page.rs` has changed | |
| `cargo test -p mosaic_preview` | 33 pass, `how_long_answers_take` is ignored. `a_tool_uses_every_window` ran 30 times more, because it found two mistakes that didn't show each time | `c30dedafe`, 17:47 |
| `cargo test -p mosaic_cli --test program` | all of it: 110 pass, 2 ignored. Only `seeing`: 8 pass | all at `7526d980f`, 17:35; `seeing` at `3a2d95c57`, 18:53 |
| `cargo test -p mosaic_cli --test terminal` | all of it: 35 pass, 1 ignored, and `gallery::rows` failed, which the shared branch has corrected since. Only `running`: 12 pass, with `an_app_with_several_windows` | all at `aefd931d8`, 16:54; `running` at `3a2d95c57`, 18:54 |
| `cargo test -p mosaic_tools --lib` | 233 pass, and `what_is_asked_for_comes_after_the_end` failed: the test expected a wrong word. It is corrected since, and **not run** again | `d60bac620`, 18:52 |
| `cargo test -p mosaic_mcp` | passes; **not run** since `--test` came in | `aefd931d8`, 16:54 |
| `cargo clippy -p mosaic_interp -p mosaic_preview -p mosaic_cli --all-targets --no-deps -- -D warnings` | passes | before `aefd931d8`; **not run** since the tools came in |
| `cargo check` of `mosaic_play`, `mosaic_lsp` and `mosaic_c` | **not run** to the end | |

### A test as a sample
`mosaic tree` and `mosaic render` take `--test "a long name"`, and the tools of `mosaic mcp` take `test`. *Seeing* in `tools.md` says what they do.
- **The test runs as with `mosaic test`**: the same clocks, limits and stand-ins, so it passes or fails here as it does there. Only pictures that it compares with aren't written.
- **What is on the screen stays for whoever looks.** `mosaic test` takes everything away at the end, and a test can fail at that too. If something listens to that or cleans up, the test runs a second time, only for the verdict. Few tests have that.
- **`--size` comes after the end**, like a person who changes the size of the window. If it counted from the start, another test would run, and one with `at (390px, 844px)` in it couldn't follow anyway. `--props`, `--with`, `--locale` and `--time` are refused, because the test says all that itself.
- **With a component, only the first of these in each window.** All of a list would be the whole picture again.
- A test that has failed is shown as it was then. Its code doesn't run any more, so `--size` and `--dark` change nothing.

**Tests:** the table above has `mosaic_tools`, `mosaic_interp` and `mosaic_cli`. Of the 11 tests in `stage/tested/tests.rs`, 10 pass. `what_is_asked_for_comes_after_the_end` failed, because it expected the word "light", which no heading has. It is corrected, but **not run** again; the output of that run has what its first part expects now, and the other two parts were tried by hand. **Not run:** the new test `shows_what_a_test_reaches` of `mosaic_mcp`, and `clippy` with `--test` in it.

**By hand**, with a debug build of 18:53, 18 commands in the package `docs/work/local/seeing-2/samples`, and four pictures that were looked at: `tree` and `render`, with `--size`, `--dark both`, `--json`, and with a component. All did what *Seeing* in `tools.md` says.

`docs/work/local/seeing-2/samples` has a name that two files have, a test that fails in the middle, one without anything on the screen, two with a clock, one that never ends, and one with two windows.

`mosaic test` in `examples/apps/sheet` needs 1525 million instructions, and 1523 before (`valgrind --tool=callgrind`, debug builds of 18:53 and 17:38), and 0.11 s with both. From the code: the end of a test is one run of this test, or two with `disappear`, tasks or `defer`, and a failed one is shown once also with `--dark both`. `mosaic test` still goes its own way, through `run_tests`.

### A window without a size
It is 1280 by 800, and smaller if the screen is, with its bars and the frame of the window: with `mosaic run`, in built programs, and in windows that a library opens. All of them have it from `WindowOptions` in `mosaic_shell`. The same counts for a size that the program says. A `min_width` still holds, and so does the size of a window that can't be resized or has a place of its own, which Mosaic never asks for. Phones and terminals give the size themselves.

| | Tried | How it knows |
|---|---|---|
| X11 | Xvfb with openbox and without a window manager, 1024 by 768 and 1920 by 1080, also with twice the pixels and with a panel | `_NET_WORKAREA`, and the window manager says how large the frame gets |
| Wayland | GNOME's mutter and KDE's KWin without a display, in both sizes: 1024 by 732 with our title bar, and 1280 by 800 | `configure_bounds`. Nothing is known where a server doesn't send it |
| Windows | Nobody has compiled or tried it, only read it | the work area of the monitor, less the frame |
| macOS | Nobody has compiled or tried it, only read it | `visibleFrame` of the screen, less the title bar |

On X11 with several monitors, the work area is that of all of them together, so a window can still be larger than one.

Tested at 18:35 with a build of 18:07, which has the same code: `x11` 11 passed, `rare` 15 passed, and `docs/work/local/seeing-2/sizes.sh` for mutter and KWin. **Not run:** the test in `src/options.rs`, which didn't compile until `d3614e174` because two modules there were called `tests`, and the test file `wayland`.

### What the icons cost
Release builds, with others compiling at the same time (load 15 to 25 on 4 cores): the best of 30 runs, and instructions from `valgrind --tool=callgrind`. The build before is `85a613d03`, and the one after has the shared branch of 14:03 in it too.

| | Instructions, millions | Processor, ms | Memory, MB |
|---|---|---|---|
| Parsing `lucide.mos` alone | 31 | 4 | 7 |
| `tree examples/counter.mos` | 181 → 146 | 39 → 33 | 48 → 43 |
| `check examples/counter.mos` | 158 → 123 | 33 → 27 | 37 → 32 |
| `render examples/counter.mos` | 220 → 186 | 42 → 42 | 48 → 44 |
| `tree examples/mail` | 339 → 307 | 76 → 74 | 65 → 61 |
| `check` of a wrong icon | 165 → 206 | 34 → 39 | 36 → 38 |

A wrong icon costs more now, because its check starts again. The clock says nothing here: it differs by more than that from run to run. `mosaic.wasm` wasn't built again, so nobody has measured the playground.

### How the icons were tested
With the shared branch at `ab4539ea9`, on Linux only.

- New tests in `icons.rs`: every icon that is left has the same tree, with the same places, as in the whole file; the library and five examples give the same messages and the same code with some of the icons as with all; eight kinds of wrong names get the same help; two programs in one process have their own icons, also after a change.
- `golden` compares `check`, which has all icons, with `diagnose`, which has some, for every case. They agree everywhere.
- The command from before and the one after gave the same answers to 173 of 176 questions: `check`, `check --json` and `tree` for 40 examples and 17 programs with mistakes, most of them about icons, and `icons` and `docs`. The other three are `tree` of `apps/calendar`, `ports/drawing_board` and `ports/glow`. Only the places of problems differ there, because of `9bf6143c8` on the shared branch.
- With `MOSAIC_STD_TEXT=names`, as in the playground, the new tests pass too, except for the help that comes from the words for icons, which aren't in that library.
- `cargo test`, with the examples in the documentation: `mosaic_lsp` 107 passed, `mosaic_mcp` 64 passed, `mosaic_tools` 215 passed and 4 failed. Of `mosaic_check`, the 93 tests inside, those 10 examples and `examples`, `library`, `described`, `look` and `random_packages` pass, `golden` and `certain` fail. The other test files of `mosaic_check` weren't run.

**What fails is so on the shared branch too**:

| Test | Seen there |
|---|---|
| `golden`: one case each in `drawing`, `languages` and `types`, three in `habits` | run there, with the same output |
| `mosaic_tools`: `what_is_offered_is_proved`, `problems_are_told_where_they_are_written`, `what_is_shown`, `closed_layers_are_not_on_the_screen` | run there, the same four |
| `certain`: the fix "use `…` alone" is new | not run there; its cases have this fix, and its `certain.txt` doesn't |

## Questions
1. *Answered:* tests are the samples, and there is no other way to write one. `--test` shows them.

## To go on
1. A new test in `mosaic_preview` should ask for the tree of the second window, for assistive programs: `shown/tests.rs` has one for the first.
2. Run what the table under *How the windows were tested* names as not run.
3. The interpreter makes all windows when its platform is `web`, where the spec has only the first (`Runtime::start` in `mosaic_interp/src/runtime/windows.rs`). The board has said to leave that until the page and the interpreter are compared with two windows.

For `--test` and the size of windows:

4. What *A test as a sample* and *A window without a size* name as not run, but for what stands at the top.
5. `cargo check -p mosaic_shell` for Windows and macOS. In `Window::place` (`windows/window.rs`), a monitor that the system says nothing about counts as one of 1 px, so the window would be that small: `first_size` needs a 0 there.

The tools of `mosaic mcp` came with `local/live`, so they are not done here.

## For others
**Changed in `mosaic_interp`**, because `run` can't do without it. The first two are as in built programs:
- In a terminal, only the first window of an app is made.
- `window.close()` and `window.set_title()` are about the window of the component that calls them. They always meant the first one, so *Close* in a second window ended the program, in `mosaic try` too.
- `Session::reload` and `Runtime::change_program` keep the size and the focus of each window, and closed ones closed. `Runtime::windows` still has those that a stop at the start has left without content.
- When a change takes away the `page(title: …)` that gave a window its title, the window gets its own title back.
- `Runtime::is_stale` says whether a window needs a frame.

The interpreter still makes all windows when its platform is `web`, where the spec has only the first one. Tools and tests run under that name, so this isn't changed.

**Where this branch meets others.** `Shown` and `Preview` have several windows, and everything is about one of them, as in `Session`: call `use_window(number)` before `event`, `frame`, `asks`, `next` and so on. What belongs to one window is in `Pane` (`shown.rs`) and `View` (`preview.rs`), never in `Shown` or `Preview`.

- **The shared branch is in**, as of `0b6718bac`, with its screen readers. What assistive programs know is kept for each window: `is_another` in `Pane`, `told` in `View`.
- **`local/editor-preview`** (seen at `de96ea6eb`) collides in three places:
  - `mosaic_check/src/used.rs`: both are needed. Its `check_what_is_used` gets the way of this side: parse all files but the icons, take `used_icons`, call `check_with`, and the same with all icons if that gives nothing. `check_with` gets `shown` as one more argument, for `used.shown` and `used.has_shaded`. So the preview of one file parses fewer icons too.
  - `mosaic_tools/src/stage/script.rs`: make `Key` as there, then the lines for `Subject::Test` from here with that `key`. In `take`, `tests` and `defaults` both stay.
  - `mosaic_play/src/show.rs`: right there, with `spirv: None` in its `options()`. Its `runnable` has moved to the stage, where `defaults: true` stands already.
- **`local/desktops-2`** (seen at `81c34bb6a`) collides in `examples/probe.rs` and `tests/x11.rs` of `mosaic_shell`: both sides add to the same places. `playground-2` and `fonts-2` don't collide.
- **`local/live-2`** (seen at `f80fab9d7`) collides in `live.rs`, `preview.rs`, `shown.rs` and `window.rs`. What it does with `Lookout` is right, and the windows are right here. Its `Waiting::is_open` has to begin with `program.use_window(asked_about(question))`, before it looks at a size or calls `look_out`; its `arrange` in `preview.rs` writes to `self.view().unpainted`; `next_for_tools` goes into `after` in `window.rs`, where the time for `wake_at` is worked out over all windows, and counts also if one of them is due. `question_is_elsewhere` goes. In `mosaic_interp/src/runtime.rs`, `tasks.rs` and `windows.rs` only lines with `use` and `mod` collide: keep both. The same in `mosaic_tools/src/stage/mod.rs`, and in `offstage.rs` both new functions stay.
- **`local/race-editor-2`** (seen at `7d7408ba5`) collides with the icons in `mosaic_check`: see below. In `mosaic_preview` only `lib.rs` collides.

**Also changed in `mosaic_interp`**, for `--test`: `Session::after_test` runs a test and keeps what is on the screen, `set_look` leaves alone what a test has said about its window, and `has_same_picture` compares without writing. In `mosaic_preview`, three matches on `Subject` have one more case.

**Changed in `mosaic_shell`**: the size of a window that nobody said one for, and `WindowOptions::first_size`, which makes it fit.

**Whoever joins `local/race-editor-2`**: it makes the names and types of the library once for the process, with all icons, and changes the same lines of `project.rs`, `used.rs`, `collect.rs` and `finish.rs`. Both fit together if what is kept has every file of the library but the icons, and `declare` gets these with the files of the program: from `used_icons` where only the used code of the library is checked, and whole otherwise. A command that checks once then wins from this branch, and a server that checks again and again from that one. Nobody has tried it.
