# Typing, its first steps
Status: working
Updated: 2026-12-25 08:43 UTC
Paths: this report, `std/core/editing.mos`, `examples` (what uses a history), the tests of the library; `mosaic_shell`, `mosaic_rt`, `mosaic_scene`, `mosaic_play` and the codec of `mosaic_interp` (step 3); chapters 12 and 13; then step 2a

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

## How it was tested

Linux with x86-64, 4 cores.

- `cargo test -p mosaic_interp --features check --test library editing`: passes.
- The tests of the programs in the interpreter, without the optimizer and with it (`release`): sketch 1, sheet 11, sqlime 85, orca 101, drawing_board 252, piano_roll 298. All pass.
- `python3 skills/check.py`: 35 examples, no problems. `cargo test -p mosaic_check --test documents`: 3 pass.
- Step 3: `mosaic_scene`, `mosaic_play` and `mosaic_tui`: 668 tests pass. `mosaic_shell`, on Linux: all pass. `mosaic_rt --features test-host`: 52 pass. `mosaic_interp --lib`: 118 pass.
- New tests: `no_key_is_lost_after_autofocus`, `keys_right_after_a_layer_came_or_went` and `other_keys_wait_for_the_frame` in `mosaic_scene`, the table of `told`, composing a word again with undo, and a word that was taken in again in `field.rs`.
- **Not tested**: a real keyboard of a phone or a Mac. What they do is only tried with calls to `field.rs` in its unit tests, which run everywhere. `cargo check -p mosaic_shell` passes for macOS, iOS, Android and Windows (MSVC), but that code wasn't run.
- `cargo test -p mosaic_js --test library`, in the night: all 15 tests fail, on the shared branch too, for a reason that has nothing to do with this (see *For others*). Nothing about `editing` is wrong in what they print.

## Questions

1. **May two programs keep a history of their own?** `piano_roll` calls `begin()` before it knows whether anything changes, and only a real change makes a step and forgets what can be redone. It also numbers the states, to know which one was saved. In `drawing_board` a step is a list of changes, which are applied to what is there now, so what came in between stays, and undo goes on until something looks different. `History.step` forgets what can be redone at once. For `piano_roll` it would be enough if `History` waited for the first real change, but then `T` has to be `Equatable`, or each program compares by itself. I left `History` as it was designed, because the other four are shorter with it.

## For others

- **`mosaic_js`**, from step 4 of the design on: its function for what was written answers the table `crates/mosaic_scene/src/edit/told.txt`. Please read that file in its test, and don't copy it.
- **`mosaic_js`**: `zone_offset` gives `NaN` in JavaScript for `NaN`, both infinities and very large numbers, and 0 in the interpreter. This alone lets all 15 tests of `--test library` fail (8 answers are wrong, and all of them are this function).

- **`system-look`**: `text_scale` in `mosaic_shell/src/event.rs` is only used on Linux, so `clippy -D warnings` fails for `mosaic_shell` on macOS, Android and Windows (`function text_scale is never used`). It came with `a73f092e`, which says that it is unfinished.

## To go on

Steps 1 and 3 can be joined as they are. What is left is step 2a, of which nothing is begun:

1. `Shortcut` and `Command` in `std/core/editing.mos`, with `label`, as section 6 of the design has them.
2. `Keys(shortcut:)`, `Tooltip`, `MenuItem` (which gets `detail: string`) and `CommandPalette` in `std/ui`.
3. The message and the fix for `keys: "…"`, and the 45 places in `examples`, `skills` and `site` that have it.
4. `label` in `mosaic_js`, which belongs to the cloud.
