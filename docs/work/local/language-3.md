# the language's part of additions 19 and 20
Status: working
Updated: 2026-12-25 05:57 UTC
Paths: this report, `crates/mosaic_syntax`, `crates/mosaic_check`, `crates/mosaic_ir`, the grammars in `editors/`, `language.md` and the chapters. Also the interpreter and both generators for the defaults of cases, `std/ui/views.mos` for the two borders, and one line of `crates/mosaic_play/src/compile.rs`

**Nothing here has been compiled or tested yet.** It was written while the computer had to be quiet. Don't take it in before this line is gone.

## Done
Written, with rules, chapters and cases, but not tried:

- **Whether somebody handles an optional event (point 1)**, `275be1ba`. `back != none`.
- **`raw` in front of the value of a branch (point 1)**, `90221d15`.
- **Defaults for what a case of an enum holds (point 1)**, `6b70c37d`. The IR has `Case.defaults` for that, which the interpreter and both generators read when they decode JSON.
- **`border_x` and `border_y`, and `for i in things.indices` without a `key` (point 1)**, `1ca04c7b`.
- **What only runs on other platforms isn't in a build (the first half of point 2)**, `40ace4bf`. `MonoOptions::target` makes `system.platform()` a constant before `mono` copies anything, and only the branches that it leads to stay. With a second implementation of `system` in the program, everything stays.

## How it was tested
Not at all. The cases in `tests/cases` and `tests/golden` have no expected lines from a run yet, and `parser.c`, `codes.typ` and `properties.typ` aren't made anew.

## Questions
None.

## For others
- Whoever makes a program for one target sets `MonoOptions::target`. So far only the playground does, with `web`. `mosaic run` doesn't, and I found no other place in `mosaic_tools` that generates code for a target.
- `mosaic_ir::Case` has the new field `defaults`. An empty list means that there are none.

## To go on
1. Take in the shared branch, compile, correct, write the expected lines and read them, make the generated files anew, clippy, then the first `ready`.
2. Entry 69 of `site` says that a view can't call `system.platform()`. The checker already has a rule that allows it, and `tests/targets.rs` has a view that does. See whether that is enough.
3. `can_hover` (the second half of point 2). It goes through the checker, the interpreter, both generators, the scene and the ABI, so not without a compiler.
4. Points 3 to 8 of the board.
