# Typing, its first steps
Status: ready
Updated: 2026-12-25 13:04 UTC
Paths: this report, `std/core/editing.mos`, `std/core/commands.mos`, `examples` (what uses a history), the tests of the library; `mosaic_shell`, `mosaic_rt`, `mosaic_scene`, `mosaic_play` and the codec of `mosaic_interp` (step 3); chapters 12 and 13; for step 2a what shows keys in `std/ui`, `mosaic_check/src/body/shortcuts.rs`, and every `keys: "…"` in `examples`, `site` and the galleries of `mosaic_cli` and `mosaic_tools`

On [the third machine](machine-3.md). It builds steps 1, 3 and 2a of [`typing.md`](../../design/typing.md#16-in-which-order-it-is-built).

## Done

**Step 1 is finished.**

- **`TextRange`, `EditedText` and `History`** are in `std/core/editing.mos`, as the design has them.
- **32 questions** about them in `crates/mosaic_interp/tests/library/editing.mos`. One compares `moved` with the same rule written in the simplest words, for all ranges in a text of 7 letters. They run in the interpreter, and are listed for JavaScript.
- **Four programs use `History`** and have lost their own: `sketch`, `sheet`, `sqlime` and `orca` (`history.mos` is gone). `orca` goes back 200 changes now, and not without an end.
- **`piano_roll` and `drawing_board` keep their own**, see question 1.
- **Documents**: a section *Undo* in `skills/mosaic/references/state.md`, a line in `skills/mosaic-port/SKILL.md`, two lines in `language.md` 7. The specification doesn't list the types of the library, so nothing was to do there. `mosaic docs History` shows it.

**Step 3 is finished, too.**

- **A word that the keyboard composes again stays in the text.** A phone, or an input method for Chinese, may take a word that is already there and compose it anew. `Ime::Preedit` in `mosaic_shell` has `replace` now, the part of the text that it stands for, and `Input::Compose` in `mosaic_scene` has `over`. Until now such a word was deleted and written again, which made two steps for undo and told the program about a deletion that nobody had made. Android, iOS and macOS send it, through `field.rs`, which they share. The input methods of Wayland, X11 and Windows never do this, so they send `None`.
- **`Input::Replace`** corrects a word in a single change, as a keyboard does with its suggestions. It is one step for undo.
- **`told`** (`mosaic_scene/src/edit/told.rs`) says what somebody has written, from the text before and after: the new text, and the part of the old one that it takes the place of. Its 18 questions are in a table, `told.txt`, so that the runtime for browsers can answer the same ones.
- **The focus is settled before the next key.** If a program opens a layer or shows a view with `autofocus`, and the next key comes before the next frame, the key goes to the new view. Before, it went to the old one, so somebody who types fast lost letters, or wrote them into the wrong field. `Scene::input` does this only for keys, texts and input methods, and only if something new may take the focus. All else waits for the frame, as before. In browsers the focus moves at the end of the same turn already, so nothing was to do there.
- **Documents**: chapter 12 (a word that is composed again), chapter 13 (*Before the next key*), `language.md`, `typing.md` (which steps are built, and the row about Android), and `skills/mosaic/references/input.md`.

**Step 2a is finished, too.**

- **`Shortcut` and `Command`** are in `std/core/commands.mos`. `Shortcut("s")`, `Shortcut.types("n")` and `Shortcut.key(.f5)` are values, `s.fits(k)` asks whether a key is this one, and `s.label()` gives `⇧⌘Z` or `Ctrl+Shift+Z`. `Command` has moved there from `pickers.mos`, and has `keys: Shortcut?`, `more_keys`, `disabled` and `fits(k)`.
- **`Keys(shortcut: s)`, `Tooltip`, `MenuItem` and `CommandPalette`** show a shortcut as the system writes it. `MenuItem` has `detail` for other texts at its end. A command that is `disabled` is gray in the palette and does nothing.
- **A certain fix for `keys: "⌘S"`**: the checker reads the text and writes `Shortcut("s")`, `Shortcut.key(.f5)` or whatever it says, also for `Cmd+Shift+Z`, `⌥⇧⌘S`, `Alt+N`, `Shift+↑` and `Page Up`. `shortcut.text` is new, for `Shortcut("S")` and `Shortcut("Ctrl+S")`, with a certain fix as well.
- **All 45 places** use it. `mosaic fix` changed 42 of them alone. By hand: two clicks in `piano_roll` and three numbers in `uptime`, which are a `detail` now, and `drawing_board`, which made the texts itself. Its tooltips say "Rectangle — R or 2" now, as the original does.
- **Documents**: chapter 13 (*Shortcuts as values*), `language.md` 7, `typing.md`, `skills/mosaic/references/input.md`, and the explanation of `shortcut.text`.
- **What is different from the design: `label` is written in Mosaic**, and not in every runtime. It asks `system.platform()`. So the interpreter, C, JavaScript and the terminal have it without a line of their own, and a test can look at the labels of any system. It costs one thing, see *For others*: a Mac's browser shows `Ctrl+S`.

## How it was tested

Linux with x86-64, 4 cores.

- `cargo test -p mosaic_interp --features check --test library editing`: passes.
- The tests of the programs in the interpreter, without the optimizer and with it (`release`): sketch 1, sheet 11, sqlime 85, orca 101, drawing_board 252, piano_roll 298. All pass.
- `python3 skills/check.py`: 35 examples, no problems. `cargo test -p mosaic_check --test documents`: 3 pass.
- Step 3: `mosaic_scene`, `mosaic_play` and `mosaic_tui`: 668 tests pass. `mosaic_shell`, on Linux: all pass. `mosaic_rt --features test-host`: 52 pass. `mosaic_interp --lib`: 118 pass.
- New tests: `no_key_is_lost_after_autofocus`, `keys_right_after_a_layer_came_or_went` and `other_keys_wait_for_the_frame` in `mosaic_scene`, the table of `told`, composing a word again with undo, and a word that was taken in again in `field.rs`.
- **Not tested**: a real keyboard of a phone or a Mac. What they do is only tried with calls to `field.rs` in its unit tests, which run everywhere. `cargo check -p mosaic_shell` passes for macOS, iOS, Android and Windows (MSVC), but that code wasn't run.

From 12:23 to 12:57 on a common state of the shared branch of 12:20 (`6fc7bc77e`), `hunt`, `editing`, `stops`, `messages-5` and `stacks`, on Linux with x86-64 and 4 cores, while others of these tests ran:

| Command | Result |
| --- | --- |
| `cargo test -p mosaic_check` | All pass except seven cases of `golden`, which wait for the checker's engineer, as `whole.md` says, and `kernels, over with something else than lists`, where only the place of a fix differs by a character |
| `cargo test -p mosaic_interp --features check` | All pass, with all examples |
| `cargo test -p mosaic_scene -p mosaic_play -p mosaic_preview` | All pass |
| `cargo test -p mosaic_rt --features test-host` | All pass |
| `cargo test -p mosaic_cli` | All pass |
| `cargo test -p mosaic_tools --lib` | All pass except `an_example_is_of_the_thing_itself` |
| `cargo test -p mosaic_lsp` | All pass |
| `cargo clippy … --all-targets --no-deps -- -D warnings` | Nothing, for `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_fuzz`, `mosaic_tools`, `mosaic_interp`, `mosaic_scene`, `mosaic_rt`, `mosaic_play`, `mosaic_preview`, `mosaic_shell`, `mosaic_lsp` and `mosaic_cli` |

What fails there fails on the shared branch alone too, in its own `Whole` of 12:21.

Then it took in the shared branch of 12:53, where the test of a full disk had the same correction in other words. The whole workspace compiles with it.

## Questions

1. **May two programs keep a history of their own?** `piano_roll` calls `begin()` before it knows whether anything changes, and only a real change makes a step and forgets what can be redone. It also numbers the states, to know which one was saved. In `drawing_board` a step is a list of changes, which are applied to what is there now, so what came in between stays, and undo goes on until something looks different. `History.step` forgets what can be redone at once. For `piano_roll` it would be enough if `History` waited for the first real change, but then `T` has to be `Equatable`, or each program compares by itself. I left `History` as it was designed, because the other four are shorter with it.

## For others

- **`mosaic_js`**, from step 4 of the design on: its function for what was written answers the table `crates/mosaic_scene/src/edit/told.txt`. Please read that file in its test, and don't copy it.
- **`mosaic_js`: whether the keyboard is Apple's.** In a browser, `system.platform()` is `web`, so `Shortcut.label` writes `Ctrl+S` on a Mac too. The keys themselves are right there, because `event.js` has `isApple()`. A proposal, which I haven't tried: a function `has_command_key` of the service `system`, whose value is `platform() is "macos" | "ios"` everywhere except in browsers, where it is `isApple()`. Then `label` asks it in place of the platform, which is one line in `commands.mos`. `is_apple` in `sqlime` and `drawing_board` could ask it too.
- **`seeing`**: `mosaic_preview` is a new caller of `ime`, which gives one input now, and `what_people_do_in_examples` in `crates/mosaic_cli/tests/program/trying.rs` knew the drawing and the sheet with their old undo. Both are corrected here.
- **Two tests of `mosaic_rt`**: `a_disk_that_is_full` failed whenever the output of the tests went into a file, because the limit for files held for this one too. And `services.c` had the number 26 twice since two branches came together, so it didn't compile.
- **`language-3`**: one correction in `crates/mosaic_ir/src/mono/target.rs`, which is its file. A program without an implementation of `system` of its own keeps only what its target needs. A service `for system` that only a test makes, such as the one in the tests of the library here, counted as one of the program's own, and then everything stayed. Now only those count that the running program makes. `a_system_that_only_tests_make` in `crates/mosaic_check/tests/targets.rs` looks at it.

## To go on

Steps 1, 2a and 3 are finished, and nothing is half done. Next in the design is step 2b: `command` and `commands` as arguments of every view. It touches nearly all crates, among them `mosaic_c` and `mosaic_js`, so I haven't begun it.
