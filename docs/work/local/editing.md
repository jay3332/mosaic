# Typing, its first steps
Status: working
Updated: 2026-12-25 06:19 UTC
Paths: this report, `std/core/editing.mos`, `examples` (what uses a history), the tests of the library; later `mosaic_shell`, `mosaic_rt`, `mosaic_scene` and `mosaic_tui` (step 3), and step 2a

On [the third machine](machine-3.md). It builds steps 1, 3 and 2a of [`typing.md`](../../design/typing.md#16-in-which-order-it-is-built).

## Done

**Step 1 is finished.**

- **`TextRange`, `EditedText` and `History`** are in `std/core/editing.mos`, as the design has them.
- **32 questions** about them in `crates/mosaic_interp/tests/library/editing.mos`. One compares `moved` with the same rule written in the simplest words, for all ranges in a text of 7 letters. They run in the interpreter, and are listed for JavaScript.
- **Four programs use `History`** and have lost their own: `sketch`, `sheet`, `sqlime` and `orca` (`history.mos` is gone). `orca` goes back 200 changes now, and not without an end.
- **`piano_roll` and `drawing_board` keep their own**, see question 1.
- **Documents**: a section *Undo* in `skills/mosaic/references/state.md`, a line in `skills/mosaic-port/SKILL.md`, two lines in `language.md` 7. The specification doesn't list the types of the library, so nothing was to do there. `mosaic docs History` shows it.

## How it was tested

Linux with x86-64, 4 cores.

- `cargo test -p mosaic_interp --features check --test library editing`: passes.
- The tests of the programs in the interpreter, without the optimizer and with it (`release`): sketch 1, sheet 11, sqlime 85, orca 101, drawing_board 252, piano_roll 298. All pass.
- `python3 skills/check.py`: 35 examples, no problems. `cargo test -p mosaic_check --test documents`: 3 pass.
- `cargo test -p mosaic_js --test library`: all 15 tests fail, on the shared branch too, for a reason that has nothing to do with this (see *For others*). Nothing about `editing` is wrong in what they print.

## Questions

1. **May two programs keep a history of their own?** `piano_roll` calls `begin()` before it knows whether anything changes, and only a real change makes a step and forgets what can be redone. It also numbers the states, to know which one was saved. In `drawing_board` a step is a list of changes, which are applied to what is there now, so what came in between stays, and undo goes on until something looks different. `History.step` forgets what can be redone at once. For `piano_roll` it would be enough if `History` waited for the first real change, but then `T` has to be `Equatable`, or each program compares by itself. I left `History` as it was designed, because the other four are shorter with it.

## For others

- **`mosaic_js`**: `zone_offset` gives `NaN` in JavaScript for `NaN`, both infinities and very large numbers, and 0 in the interpreter. This alone lets all 15 tests of `--test library` fail (8 answers are wrong, and all of them are this function).

## To go on

1. Step 3: `replace` in `Preedit`, `over` in `Compose`, `Input::Replace`, `told` with its table, and the focus before the next key. Nothing of it is begun.
2. Then step 2a. `Shortcut` and `Command` belong to it and aren't in `editing.mos` yet.
