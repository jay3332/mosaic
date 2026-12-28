# The joined state, with threads and the command line

Status: working
Updated: 2026-12-28 14:25 UTC
Paths: conflicts only

By the eighth machine. `local/both` with `local/works` (works in the background on threads), `local/command-line` and `local/reads` in it. Begun at 12:02 UTC from `local/both` at 0f674aaa9; what comes to that branch later is taken in here. Whoever works on `local/both` needn't do this.

## Where the two lines met
- **Handles of libraries** (`foreign.c`): one that keeps others open has the lines of those at its top. A work on another thread takes all lines of its handles, and never waits while it runs. The list of open handles and what is closed change only with a lock, and `close` of a library is never called with it. At its end a program waits for the calls that have a line before it closes anything.
- `mos_work_wait(0)` waits for all lines, in the library and in the stand-in of the tests.
- Kinds of values that a work can take are named one by one in `types/mark.rs`, so the compiler asks about each new one.
- 15 codes had no wrong program in `mosaic_fuzz`; they have one now. Two old wrong programs had become right (`case a = 1`, `out a: string`) and are others now. `int.shift` is a stop and an error, and has one explanation for both.

## What random programs found in it, all repaired
Each has a program in `mosaic_fuzz/corpus`.

- **Optimizer:** a loop or an `exists` over a part of a list that surely stops became one over nothing (`invalid IR`). Parts of an `&&` in an `expect` stay as they are written, so failures say the same everywhere.
- **Checker:** a call of a `const func` with a function value from a generic function was made a constant, which has no type parameters.
- **Pages:** a `tab_index` made a view a stop of Tab that can't have the focus, and `focusable` that changes had no effect beside it. Tab comes back to the item of a focus group that had the focus last, also when a click took it away. A modal layer is a `dialog` only if the program says so. A fixed text can have a U+0000. Keys of a loop that depend on a state, and several timers of one moment.
- **Native:** from a view with `tab_index: -1`, Tab goes on from its place and not from the first stop. Chapter 13 says so now.
- **The random programs themselves:** `&`, `^` and `|` have their order, and `t += e` reads `t` first.

## Open
- A page makes the views inside of a view before it computes its texts that change. If such a text stops the program, what the inner views print at their start comes first. Natively it doesn't.
- The generator writes headings whose levels jump.

## Tested here
The core programs in three ways, all tests of handles, callbacks, works and tasks with Clang and GCC, the checker, the binder and the tables of wrong programs. *Whole* on GitHub is running: 52313899102.
