# What stops a program, explained

Status: working
Updated: 2026-12-25 09:39 UTC
Paths: this report, `crates/mosaic_check/src/codes` (the new `stops.rs`), `crates/mosaic_tools/src/explain.rs`, and what `turn.endless` says in `mosaic_interp` and `mosaic_rt`

The task is my own: the board had no other that nobody has begun, and L 43 of the list of findings asks for it.

## Done

- **`mosaic explain` knows the 23 codes with which a running program stops**, such as `list.index`, `turn.endless` and `test.waits`. Until now it said that there is no such code, though the program had just shown it. Each has a text that says why it stops and what to do, and a wrong and a right example like the codes of the checker.
- The entries are in `codes/stops.rs`, and `codes::stops()` gives them. They aren't part of `codes::all()`, because the checker gives none of them.

- **`turn.endless` shows where it is.** A failed test named only its own first line, and "what the program does in this turn leads to more of the same". Now it shows the line with the `watch`, the handler or the `async computed` that begins again and again, and says why: "this `watch` starts again and again, because what it changes leads back to what it watches". That is the last thing that the program began by itself before the limit. Where nothing like that is known, such as for a program that asks for one operation after the other, the message is the old one. In `mosaic_interp` (`runtime/turns.rs`: `Begun`).

## How it was tested

- A test in `mosaic_check` reads all `#stop-rule`s of the specification: each has exactly one entry.
- A test in `mosaic_tools` runs the examples as `mosaic test` does. The wrong one of 16 codes stops with exactly this code, and the right one passes. For the other seven, which need a library, a graphics card or all memory, both are only checked.
- A test in `mosaic_tools` has two `watch`es that change each other, a view that grows with each `resize`, and a `watch` on an `async computed` that changes what this uses. Each is shown in its line.

## Questions

None.

## For others

- **`mosaic_js` and `mosaic_c`** have messages of their own for `turn.endless`. C has the place of the `watch` already, and JavaScript has none ("changes cause each other without an end", `runtime/src/tree.js`). I changed neither.

## To go on

The wider tests have to run: `mosaic_check`, `mosaic_interp --features check`, `mosaic_tools` and `mosaic_cli`, and clippy for the first three. Then it is ready.
