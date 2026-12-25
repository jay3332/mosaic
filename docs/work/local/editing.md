# Typing, its first steps
Status: working
Updated: 2026-12-25 05:50 UTC
Paths: this report, `std/core/editing.mos`, `examples` (what uses a history), the tests of the library; later `mosaic_shell`, `mosaic_rt`, `mosaic_scene` and `mosaic_tui` (step 3), and step 2a

On [the third machine](machine-3.md). It builds steps 1, 3 and 2a of [`typing.md`](../../design/typing.md#16-in-which-order-it-is-built).

## Done

- **`TextRange`, `EditedText` and `History`** are in `std/core/editing.mos`, as the design has them.
- **32 questions** about them in `crates/mosaic_interp/tests/library/editing.mos`. One compares `moved` with the same rule written in the simplest words, for all ranges in a text of 7 letters. They run in the interpreter, and are listed for JavaScript.

## How it was tested

`cargo test -p mosaic_interp --features check --test library editing`: passes. Linux with x86-64, 4 cores. In JavaScript it hasn't run yet.

## Questions

None yet.

## For others

Nothing yet.

## To go on

1. `cargo test -p mosaic_js --test library editing`.
2. The types for the documents: chapter 19 or the appendix of the specification that lists the library, `language.md`, the skill, `mosaic docs`.
3. `sheet`, `sketch`, `orca`, `sqlime`, `piano_roll` and `drawing_board` use `History`.
4. Step 3, then step 2a. `Shortcut` and `Command` belong to 2a and aren't in the file yet.
