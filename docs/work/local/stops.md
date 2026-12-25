# What stops a program, explained

Status: working
Updated: 2026-12-25 09:25 UTC
Paths: this report, `crates/mosaic_check/src/codes` (the new `stops.rs`), `crates/mosaic_tools/src/explain.rs`, and what `turn.endless` says in `mosaic_interp` and `mosaic_rt`

The task is my own: the board had no other that nobody has begun, and L 43 of the list of findings asks for it.

## Done

- **`mosaic explain` knows the 23 codes with which a running program stops**, such as `list.index`, `turn.endless` and `test.waits`. Until now it said that there is no such code, though the program had just shown it. Each has a text that says why it stops and what to do, and a wrong and a right example like the codes of the checker.
- The entries are in `codes/stops.rs`, and `codes::stops()` gives them. They aren't part of `codes::all()`, because the checker gives none of them.

## How it was tested

- A test in `mosaic_check` reads all `#stop-rule`s of the specification: each has exactly one entry.
- A test in `mosaic_tools` runs the examples as `mosaic test` does. The wrong one of 16 codes stops with exactly this code, and the right one passes. For the other seven, which need a library, a graphics card or all memory, both are only checked.

## Questions

None.

## For others

Nothing yet.

## To go on

What is missing is the second half of L 43: the message of `turn.endless` names the step and the view that don't come to rest. It is made in `crates/mosaic_interp` and in `crates/mosaic_rt/src/turns.rs`.
