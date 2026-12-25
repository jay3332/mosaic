# Seeing: `render`, `tree`, `try`, `run`
Status: working
Updated: 2026-12-25 09:43 UTC
Paths: as on the board: new folder `crates/mosaic_tools/src/stage/`, new commands in `crates/mosaic_cli/src/commands/`, and small commits where they are registered

## Done
- **The stage** (`mosaic_tools::stage`): a component or an app that runs without a window. `open` finds what is meant by `file.mos`, `file.mos:Component`, `Component`, an address or nothing. `Surroundings` are what is around it, and define the options for all commands at once. `Stage` runs it, and goes on after an edit with its state. Its module documentation has an example that is compiled.
- It is the same every time, nothing reaches the network, files or C, code without an end is stopped with its place, and values that nobody gave are made up. The answer says each of these.
- A program with errors isn't run and shows what `check` shows, the file that is asked for first. Errors in files that aren't needed don't prevent it: they are left out, and named.
- **`mosaic tree`**, with `--source`, `--json`, several sizes, `--dark both` and the other options of tools.md, help and completion.
- Of what the library makes, a tree has only what people can read or use. Lists of more than 30 rows from one place in the source have 20 and a line that says how many more there are; `--json` has all.
- **Only as much of the library is checked as the program uses.** This was taken over from `local/playground` (`77b1fea` to `8146680`, only `mosaic_check` and `mosaic_tools`), and extended by functions that a tool names and by what services do by themselves. It was joined with themes, templates and apps in the checker, and also looks at the backgrounds of the library if the program has a theme of its own.
- **`mosaic try examples/todo.mos 'type "New item" "Buy milk"; press enter; click checkbox "Buy milk"'`**, with all actions of tools.md, `focus` and `back`. Actions also come from a file (`--from`) or standard input (`-`). `--go-on` goes on after one that can't be done, `--tree` shows everything at the end, `--render end` or `each` makes a picture or a sheet with all steps, `--json` is for programs. Without actions it says what there is to use.
- After each action, `try` says what is different about states (`todos.items[0].done: false -> true` and not the whole list), which events were sent, what went out (requests, stored values, printed lines, a new place of the `router`), what is different on the screen by view and not by line, what has the focus, new problems, and when the program goes on by itself.
- An action that can't be done says why: nothing has this name, with the nearest names; several have it, with how to say each; the view is disabled, behind a dialog, or covered, by what and where that is made; there is nothing to go back to; the program has ended. If nothing changed, it says why where that is plain.
- `mosaic_scene` gives a dump as lines with fields, and `mosaic_interp::tools::Session` has `lines`, `token` and `window`.

### What it costs
Release build with symbols, 25 Dec, 03:27. Others compiled at the same time (load 19 on 4 cores), so the time of the processor and the instructions (`valgrind --tool=callgrind`) say more than the clock. Best of 60 runs, from the start of the process:

| Command | Clock | Processor | Instructions |
|---|---|---|---|
| `tree examples/counter.mos` | 28.5 ms | 28.0 ms | 121 million |
| `tree examples/invite_row.mos` | 38.3 ms | 30.2 ms | |
| `tree examples/mail:LetterRow` | 82.0 ms | 45.4 ms | |
| `tree examples/mail` | 77.9 ms | 50.2 ms | 198 million |
| `tree examples/apps/sheet` | 89.7 ms | 76.9 ms | |
| `check examples/mail`, to compare | 35.0 ms | 34.1 ms | |
| `--version` | 1.6 ms | 1.3 ms | |

Each further size takes 2 ms of the processor for `counter.mos` and 7 ms for `mail`, because nothing is checked again.

Where the instructions go, in percent:

| Part | `counter.mos` | `mail` |
|---|---|---|
| Parsing the library | 53 | 32 |
| Checking | 30 | 36 |
| Preparing, with `mono` and `opt` | 6 | 9 |
| Starting, first turn, layout | 6 | 11 |
| Looking for problems, with a picture for contrast | 2 | 8 |
| The tree itself | 0.1 | 0.3 |

- The goal of 50 ms is reached for a small component without a cache between runs, so there is none: nothing can be out of date, and several at once can't disturb each other. `LetterRow` reaches it in time of the processor, but was not seen to on the clock of this busy machine.
- `mail` has a theme of its own. The backgrounds of the library are looked at in it. Before this and the last merge, `mail` took 157 million instructions; how much each of the two adds wasn't measured.
- Parsing the library on two threads was left, by an estimate and not by a measurement: it would save about 6 ms, and names would get other numbers in each run, although `Symbol` is ordered by number.
- The next step would be not to parse the drawings of all icons: `std/icons/lucide.mos` was 630 of 821 kB when this was counted.

### What `render` costs
Release build with symbols, 25 Dec, 07:03. The load was 34 on 4 cores, so the clock says little: what counts are the time of the processor and the instructions. The best of 40 runs, from the start of the process, with `-o`:

| `mosaic render …` | Clock | Processor | Instructions |
|---|---|---|---|
| `examples/invite_row.mos` | 118 ms | 43 ms | 189 million |
| `examples/counter.mos` | 123 ms | 43 ms | |
| `examples/invite_row.mos --size 390x844,1280x800 --dark both` | 167 ms | 71 ms | |
| `examples/mail` | 153 ms | 82 ms | 402 million |
| `examples/mail`, three sizes, light and dark | 334 ms | 167 ms | 1067 million |
| `tree examples/invite_row.mos`, to compare | 69 ms | 38 ms | |

- The goal of 100 ms is reached in time of the processor. On the clock it was not seen, because the machine was never quiet.
- The largest part was the PNG file: 118 of 286 million instructions for `invite_row`. `mosaic_paint::png` compared five filters byte by byte for each row, also for rows that are the same as the one above. Now a sheet of 658x740 takes 9 ms and not 55, and one of 1452x1544 takes 62 ms and not 249, with files of the same size (within 1 %). Pictures with at most 256 colors have a palette.
- What is left for `invite_row` is almost all parsing the library and checking, as for `tree`.

## To go on
### `render`
- **Finished**: `mosaic render <what>` makes one picture, or a sheet with a label for each of several sizes, themes, languages, sizes of text, sets of properties, light and dark, and states. `--out` (`-o`) names a file, a folder with one file for each, or `-`. Without it, the picture goes into `.mosaic` of the package, and is shown at once in terminals with pictures (Kitty, iTerm2, Sixel). `--json` says what was made, where each picture is on the sheet, and which problems there are.
- **States**: `--after 'hover button "Save"'` does something first, with the actions of `mosaic try`. It can be there several times, and `--after ''` is the start. What moves comes to rest before the picture, and `focus` shows the ring as a key does. `tree` has it too.
- **As small as is good**: 2 pixels for each px while that is less than 600,000 pixels in all, otherwise 1, or fewer so that it has at most 1568 on its longer side, and the answer says so. What is empty below the last view of a window is left out if it is 40 % of it or more, and what would get smaller than 70 % because it is so high comes in columns, which end between lines of text. The labels say both. With `--scale` nothing of this happens.
- Each problem is said once, with the pictures that have it. A picture of only one color gets a line that nothing is to be seen.
- Where: `crates/mosaic_tools/src/stage/render/` (`mod.rs` takes the shots, `sheet.rs` arranges them, `pen.rs` writes labels, `answer.rs` is what the command says, `film.rs` is for `try`), `crates/mosaic_cli/src/commands/render.rs`, `crates/mosaic_tui/src/inline.rs` and `screen/palette.rs` for terminals, `Stage::prepare` for `--after`.
- **Not there**: `sample` tests for values, because the checker has no `test` blocks yet, and previews, which the language doesn't have: a component with `--props` takes their place. No terminal but xterm was tried by hand.

### `run`
- **Finished**: `mosaic run [what]` shows a package, a file, an address or a component in a window, or in the terminal with `--target terminal`, without a display, when the display can't be reached, and for programs that are only for terminals. What is saved shows at once, and state stays. What is wrong lies over the program, with its place, its lines and a button for fixes that are certain. A stop of the program is shown in the same way. When it is corrected, the program goes on with its state, and starts anew only if that state stops it again. Code without an end is stopped after 10 seconds.
- Where: `crates/mosaic_preview`, whose `README.md` has a table of its files. `mosaic_tools::run` has what the shared branch brought for terminals: the network, files and storage of a program, and the watchdog. Its own loop for the terminal and its sheet were left out, because `mosaic_preview` does the same for windows and terminals in one way. The tests of that loop (`running`, `gallery`, `everything` in `crates/mosaic_cli/tests/terminal`) are kept, and run with the joined command.
- **Not there yet**, and said by the command where it matters: only the first window of an app is shown; C functions can't be called; nothing is painted by a graphics card; `--json` is only for windows, one line for each event.
- **`--target web` isn't there.** The command says so in a sentence. The generator has got far since this work began: on 25 Dec at 07:36, `cargo run -p mosaic_js --example build -- <example> <folder> --dev` made pages of 20 of the 40 examples, and of what `mosaic new` makes. All 21 opened in Chromium; the six that were looked at (`garden`, `todo`, `mail`, `notes`, `counter`, `stack`) look right. For 12 it panics ("a condition that no selector can say", for example `settings` and `apps/board`), 4 weren't done after 60 seconds (`dashboard`, `ports/fluid`, `ports/puzzles`, `ports/uptime`), and 4 end with an error, 3 of them because they have no `app` or need values.
- **Next**, if somebody goes on: a small server for `--target web` in `mosaic_preview`, which makes the pages in a thread of its own (it has to outlive a panic and stop after a time), and loads the page again when a file changes. `source.rs` gives it each checked program already.
- Tried, and didn't work: `kill -INT` for a command that a script has started in the background does nothing, because shells have such commands ignore the signal, and the command respects that. `wtype` loses the first letter unless it waits first (`-s 800`).

#### What `run` costs
Release build of 25 Dec, 06:04, before the last changes. Others compiled at the same time (load 21 to 28 on 4 cores), so the best run counts, and the median says how much the others disturbed it. From the start of the process to the first picture:

| Program | Window in Xvfb, best of 9 | Median | Processor | Memory | Terminal, best of 11 to 15 |
|---|---|---|---|---|---|
| `counter.mos` | 131 ms | 209 ms | 30 ms | 46 MB | 127 ms |
| `todo.mos` | 176 ms | 248 ms | 50 ms | 53 MB | 136 ms |
| `mail` | 262 ms | 326 ms | 80 ms | 61 MB | not measured |
| `apps/board` | 359 ms | 417 ms | 120 ms | 65 MB | not measured |

The time of the processor is counted in steps of 10 ms. A program that waits uses none of it. The command has 24.8 MB and needs only `libc`, `libm` and `libgcc_s` to start (`ldd`); the libraries for windows are opened when a window is. `mosaic --version` takes 2.3 ms.

### `try`
- **Finished.** Where: `crates/mosaic_tools/src/stage/trying/` (`mod.rs` has `Attempt`, which does the actions and can go on later, and `Tried`, the answer; `steps.rs` reads actions; `refusal.rs` says why not; `changes.rs` compares two trees; `outside.rs` says what went out; `answer.rs` writes text and JSON), `stage/render/film.rs` for one picture of all steps, `differs.rs` in `mosaic_interp/src/value` for what is different between two values, and `crates/mosaic_cli/src/commands/trying.rs`.
- **Next, for the tool `try` of `mosaic mcp`**: all that it needs is there. `Subject::find`, `Surroundings::read` and `Steps::read` take the arguments, then come `Attempt::begin`, `act_all`, `picture(None).png()` for an image, or `begin_film` before and `end_film` after it for a sheet with all steps, and `end()`, whose `text` is the answer. A server can also keep the `Attempt` and go on with it in the next call: `tried()` is what was done until then.
- Later: sounds, when the language has them, and windows that a program opens. Until now windows only come from the `app`.

## How it was tested
- `mosaic_tools`: 126 tests and 7 examples in the documentation pass, among them those of the stage. Each exported component of `std` without type parameters is shown without a stop.
- `mosaic_cli`: 51 tests pass. 7 of them run `tree` in temporary folders, one on all 35 examples: each has a tree, or as many errors as `check` reports. 9 of the ports have errors on the shared branch.
- By hand: every example, 16 components of `std/ui`, loops without an end, a list of 20,000 rows, a view that is a million px high.
- **`try`**: 5 tests in `stage/trying/tests.rs`, and 8 that run `mosaic try` in `crates/mosaic_cli/tests/program/trying.rs`. One of these plays 12 stories of people on 11 examples: counter, todo, settings (two), sketch, pomodoro, chat, mail, board, sheet, player and notes. All pass.
- **After the last merge, `008e0d9a4`**, 09:26 UTC: all 72 tests of `program` and all 37 of `stage` pass. The whole of `mosaic_tools` ran last at `13f8ad5d`: 165 of 170. One of the five was `PhotoViewer` in `stage`, which is corrected; the other four are those in `docs` and `fix` below. Clippy and the format of `mosaic_tools`, `mosaic_cli` and `mosaic_interp` were clean at `95c186f7`, and `mosaic_interp` passed all its tests at `aa6dae1f`.
- `every_example` allows a view without a place now if it can't be seen: the layout of the sections in jetsnack places only one of them.
- `mosaic_check`: `golden`, `examples` and `lowered` fail. The shared branch at `2a2d88f` fails in `golden` with the same output and in `lowered` at the same place, which was tried there. `examples` was not run there; what it reports are errors in the ports.
- `mosaic_scene`: 457 tests pass. `mosaic_interp`: all pass but `a_shader_is_painted_without_a_graphics_card` in `sessions`, which stops with "no type Layer". It does the same on the shared branch at `2a2d88f`.
- Clippy and the format of `mosaic_tools`, `mosaic_cli`, `mosaic_scene`, `mosaic_interp` and `mosaic_check`.
- `cargo check -p mosaic_tools --target wasm32-unknown-unknown` passes. Nothing was run in WebAssembly, and the size of the playground with the stage in it wasn't measured.
- **`render`**: tests of the sheets in `stage/render/tests.rs`, and of the command in `crates/mosaic_cli/tests/program/render.rs`, one of them in a terminal that says that it is Kitty, iTerm2 or foot. By hand, and looked at: one and up to twelve combinations, light, dark and both, 12 px and 5304 px high, long properties, hover and focus, `ar`, a program that stops, one with errors, one that shows nothing, two windows, `mail` in six, and Sixel in xterm. Kitty and iTerm2 only by the bytes that they get, in tests.
- **`mosaic_tools` and `mosaic_cli`** after the last merges, `5a3d4758`, 09:07 UTC, load 25 on 4 cores: all 72 tests in `program` pass, and after the correction of gestures all 37 of `stage`. The whole of both ran last at 08:34 UTC, on the merge before: 160 of 164 in `mosaic_tools` and its 9 examples, 72 of 72 in `program`, 30 of 31 in `terminal` with one left out.
- **Red at `5a3d4758`**, seen in the run of 09:07 UTC:
  - `docs`: `examples_of_the_language_are_right` and `the_gallery_is_right` get a warning `style.literal`; `everything_with_other_words_exists` says that `WORDS` isn't sorted. The shared branch has commits for both, `ff336b142` and `5e9abc68c`, which aren't here yet.
  - `fix::tests::certain_fixes_do_no_harm_together`, in its case "a link with href": after the certain fixes there is `Link(href: "/x")` without a text, and `component.missing_property` is reported. The cause wasn't looked for.
  - `gallery::sizes` in `terminal`: `$` was left on the screen after quitting. It is a test of `run`, whose part below says that it is corrected and passes.
  - Clippy in the tests of `mosaic_tui`: five times `clone` of a `Color` in `areas.rs`. `mosaic_tools` and `mosaic_cli` themselves were clean at 08:11 UTC.
- **`mosaic_check`** at `008e0d9a4`, 09:42 UTC, `cargo test --no-fail-fast -p mosaic_check`: 51 red and 101 green, and the same 51 without the line for gestures, so they don't come from it. Most stop because the library has a warning, `style.literal` at `std/ui/overlays.mos:97`. The shared branch has corrected that in `ff336b142`. What is red after that isn't known.
- `mosaic_paint`: the 6 tests of `png` and the 3 of `golden` pass (08:12 UTC). Clippy finds two older places in `sides.rs` (`is_multiple_of`), which weren't touched.

- `run`: 12 tests without a window in `crates/mosaic_preview`, and 31 in a pseudo terminal with the real command (`crates/mosaic_cli/tests/terminal`): changes that keep the state, mistakes, stops, files of a dependency, a new package, storage, the clipboard, and each example while somebody presses keys and the mouse at random (`everything`). That one takes three to four minutes on a busy machine.
- `run` by hand: in Xvfb, `mosaic new garden` and `mosaic run` as somebody does it for the first time, with clicks, a change of words, two mistakes, a stop and its correction; in sway at a scale of 1.5, `todo.mos` with typing, a mistake and closing by the compositor. The pictures of both, and those of a terminal in dark and light, were looked at. `SIGTERM` ends it with 0.
- All of `mosaic_cli`, `mosaic_preview`, `mosaic_tools` and `mosaic_tui` after the last merge (`65a64c61`): green but for five tests of `mosaic_tools`: `docs::tests::everything_with_other_words_exists`, `examples_of_the_language_are_right`, `the_gallery_is_right`, `fix::tests::certain_fixes_do_no_harm_together` and `stage::tests::components_of_the_library_are_whole` ("PhotoViewer: the checker has reported this as wrong"). They look at the library, its documentation and the fixes of the checker, which are as on the shared branch at that time but for a comment. They weren't run there. `gallery::sizes` was red too, was corrected, and passes.

Not tested: macOS and Windows. Not made: values from a test's `sample`; they come from types and names.

## Questions
1. **Should `--touch`, `--reduced-motion`, `--time` and `--source` be in tools.md?** They are there meanwhile, and named in the help.
2. **Is a stop of the program a problem of the program (1)?** It is meanwhile. What the scene finds, such as poor contrast, doesn't change the number that `tree` ends with.

## For others
- **`mosaic_check`**: `stale_lambdas` stops the checker with an index out of bounds (`kept.rs:94`): functions are made after `effects` has filled `does`. The test `lowered` shows it.
- **Lazy columns** (`mosaic_scene` or the interpreter): with something before the `for`, everything is made and the count is 0. With only the `for`, 8 of 500 are made. `examples/apps/sheet` and `seven_guis` have this, and pay for all their cells:
  ```
  export component A {
    Scroll(height: 100px) {
      Column(lazy: true) {
        Text("head")
        for i in 0..<500 key i { Text("$i", height: 20px) }
      }
    }
  }
  ```
- **`mosaic_ir`**: `split_dark` in `opt` needs an `app`. Without one, values of the light theme are written into the program, and `dark` changes no colors. The stage gives each program an app for this.
- **`playground`**: the joined `used.rs` is here. The merge is the same work there: `checker.rs`, `comps/members.rs`, `look.rs`, `templates.rs`, `themes/shades.rs`.
- **tools.md**, to propose for `try`: the actions `focus` and `back`; `--from`, `--go-on`, `--tree`, `--render end` or `each`, `--out`.
- **tools.md**, to propose for `render`: `--after`, for `tree` too; several `--theme`, `--locale`, `--text-scale` and `--props`; `--out` with a folder or `-`; the folder `.mosaic`; pictures in terminals; at most 1568 pixels, columns, and what is left out if it is empty. For `mosaic mcp`: `Shots::take` and `Shots::sheet(None)` make its picture.
- **`mosaic_check`**: `use Hand(…)` didn't say that it uses the gesture, so gestures of the library had no code when a program was run, and everything with `PhotoViewer` stopped with "the checker has reported this as wrong". One line in `body/view/gesture.rs`, in a commit of its own. The shared branch has the same line since `5e9abc68c`, and a second time further down in the same function. One of the two there can go; it does no harm.
- **`mosaic_paint`**: `png::encode` is new inside, see *What `render` costs*. It is used by many tests, and gives the same pixels.
- **Windows of an app** (`mosaic_interp`): `Session::resize` gives all windows one size, so a second window is shown as large as the first, whatever it says itself.
- **tools.md**, to propose: `--touch`, `--reduced-motion`, `--time`, `--source`; `--size 390` without a height; whole px in trees; the lines "made up", "waits for" and "left out"; long lists shortened as text.
- **The shared branch** (`mosaic_tools`, `mosaic_cli`): `crates/mosaic_tools/src/run/{terminal,sheet,source}.rs` are gone, `Watchdog` is public and has `forgive`, `system::folder_for` takes a name, `Workspace` has `forget`. Whoever changes these files there will get a conflict: what they did is in `crates/mosaic_preview/src/{terminal,shown,source}.rs` now, and `problems.mos` is what lies over a program.
- **`mosaic_tui`**: `Screen` takes several scenes, each in front of the one before. `set_title("")` loses the title that the terminal had.
- **`mosaic check --watch`** can answer that a program is right while an editor or a shell writes a file: such a file is empty for a moment, and an empty file has no mistakes. The test `watch::every_change_gives_an_answer` failed once in this way on a busy machine, and passed 8 times in a row afterwards. The cause is likely and not proven. `mosaic run` waits a quarter of a second when a changed file is empty (`source.rs`).
- **Fields of one line** (`mosaic_scene`, `edit/change.rs`): line breaks in pasted text go away, so "milk⏎bread" becomes "milkbread". Chromium puts a space there (tried), which is what people want.
- **Three examples have no `app`** and need values: `checkout`, `invite_row`, `kernels`. `run` shows the first two with values that are made up; `checkout` also needs `--with payments=Bank`, which the message says.
